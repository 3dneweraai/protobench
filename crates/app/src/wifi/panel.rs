//! The network, beside the bench: what it is called, who is in it, the pages
//! the program serves and what it asks for.

use std::collections::BTreeMap;

use eframe::egui::{
    self, Align, FontId, Key, Layout, RichText, TextEdit, Ui, Vec2, WidgetInfo, vec2,
};
use protobench_project::{
    OnAir, Served, Wireless,
    air::{Air, Ip, Opened, Went},
};

use super::{
    Standing,
    html::{self, Page, Piece},
};
use crate::{
    app::App,
    sharing::field,
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// So many of what was asked and said are shown, the last of them.
const SHOWN: usize = 8;
/// And so much of what is no page.
const LONGEST: usize = 2_000;

/// How the panel was left.
#[derive(Debug, Default)]
pub(super) struct Panel {
    /// The name and the password being written, until they are taken.
    name: Option<String>,
    password: Option<String>,
    /// The path to open.
    path: Option<String>,
    /// What was opened last, read for what there is in it.
    read: Option<(u64, Page)>,
    /// What was written in its fields, by the form and the name of each.
    filled: BTreeMap<(usize, String), String>,
    /// The page of the server that is being written, and the one it was.
    writing: Option<(Served, Option<String>)>,
    topic: String,
    message: String,
}

/// What was asked for in the panel.
enum Done {
    /// The network is another one.
    Set(Wireless),
    /// Something to do on it.
    Do(OnAir),
}

impl App {
    /// The column of the network.
    pub(super) fn wifi(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        ui.set_max_height(size.y);
        let mut done = None;
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Wi-Fi of the bench", "Wi-Fi da bancada");
                ui.label(RichText::new(name).font(theme::bold(14.0)).color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.clear_column();
                    }
                });
            });
            ui.add_space(4.0);
            let tall = (size.y - 28.0 - 28.0 - 4.0 - 12.0).max(60.0);
            egui::ScrollArea::vertical()
                .id_salt("wifi")
                .max_height(tall)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let panel = self.states.get_mut::<Panel>();
                    let sim = &self.sim;
                    let network = sim.opened.project.wireless();
                    if let (Some(network), Some(air)) = (network, sim.built.air()) {
                        done = panel.show(ui, t, &network, air);
                    }
                });
        });
        match done {
            Some(Done::Set(now)) => self.set_wifi(now),
            Some(Done::Do(what)) => {
                if let Err(why) = what.check() {
                    self.tell(&why);
                    return;
                }
                self.sim.on_air(what);
                if !self.sim.running {
                    self.tell(tr(
                        "It goes when the board runs",
                        "Isso acontece quando a placa rodar",
                    ));
                }
            }
            None => {}
        }
    }

    /// Puts another network around the bench, when it can be one.
    fn set_wifi(&mut self, now: Wireless) {
        if let Err(why) = now.check() {
            self.tell(&why);
            return;
        }
        let panel = self.states.get_mut::<Panel>();
        (panel.name, panel.password, panel.writing) = (None, None, None);
        self.change(|project| {
            // One that is as usual has nothing to say.
            project.network = (now != Wireless::default()).then_some(now);
        });
    }
}

fn say(ui: &mut Ui, text: &str, ink: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::regular(12.5)).color(ink)).wrap());
}

fn address(ip: Ip) -> String {
    ip.map(|part| part.to_string()).join(".")
}

/// A field with its name over it. Answers whether it was left with Enter.
fn named(ui: &mut Ui, t: Tokens, name: &str, text: &mut String, hint: &str) -> (bool, bool) {
    ui.label(
        RichText::new(name)
            .font(theme::regular(11.5))
            .color(t.ink_dim),
    );
    bare(ui, t, name, text, hint)
}

/// The same with no name to be seen. Answers whether it was left, and whether
/// that was with Enter.
fn bare(ui: &mut Ui, t: Tokens, name: &str, text: &mut String, hint: &str) -> (bool, bool) {
    let edit = TextEdit::singleline(text)
        .id(ui.scope_id().with(name))
        .font(FontId::monospace(12.0))
        .text_color(t.ink)
        .hint_text(RichText::new(hint).color(t.ink_faint))
        .desired_width(f32::INFINITY);
    let edit = field(ui, edit);
    edit.widget_info(|| WidgetInfo::labeled(egui::Role::TextInput, true, name));
    let is_left = edit.lost_focus();
    (
        is_left,
        is_left && ui.input(|input| input.key_pressed(Key::Enter)),
    )
}

impl Panel {
    fn show(&mut self, ui: &mut Ui, t: Tokens, network: &Wireless, air: &Air) -> Option<Done> {
        let standing = Standing::of(air);
        let mut done = self.network(ui, t, network, &standing);
        theme::rule(ui);
        done = self.opened(ui, t, air, &standing).or(done);
        theme::rule(ui);
        done = self.asked(ui, t, network, air).or(done);
        theme::rule(ui);
        self.said(ui, t, air).or(done)
    }

    /// What it is called, and how the program is doing with it.
    fn network(
        &mut self,
        ui: &mut Ui,
        t: Tokens,
        network: &Wireless,
        standing: &Standing,
    ) -> Option<Done> {
        let mut done = None;
        let is_on = *standing != Standing::Off;
        let states = [(true, tr("On", "Ligado")), (false, tr("Off", "Desligado"))];
        if let Some(on) = theme::segmented(ui, &states, is_on)
            && on != is_on
        {
            done = Some(Done::Do(OnAir::Switch(on)));
        }
        let (told, ink) = told(standing, network);
        say(ui, &told, if standing.is_stuck() { t.warn } else { ink(t) });
        if let Standing::Elsewhere(other) = standing {
            let name = format!("{} {other}", tr("Call it", "Chamar de"));
            if theme::main_word(ui, &name).clicked() {
                let name = other.clone();
                done = Some(Done::Set(Wireless {
                    name,
                    ..network.clone()
                }));
            }
        }
        let name = self.name.get_or_insert_with(|| network.name.clone());
        let title = tr("Name of the network", "Nome da rede");
        let (left, _) = named(ui, t, title, name, "");
        if left && *name != network.name {
            let name = name.clone();
            done = Some(Done::Set(Wireless {
                name,
                ..network.clone()
            }));
        }
        let kept = network.password.clone().unwrap_or_default();
        let password = self.password.get_or_insert_with(|| kept.clone());
        let title = tr("Password", "Senha");
        let hint = tr("none: the network is open", "nenhuma: a rede é aberta");
        let (left, _) = named(ui, t, title, password, hint);
        if left && *password != kept {
            let password = Some(password.clone()).filter(|password| !password.is_empty());
            done = Some(Done::Set(Wireless {
                password,
                ..network.clone()
            }));
        }
        say(
            ui,
            tr(
                "As the program has them. It goes in the project, which others read: never a \
                 real one.",
                "Como estão no programa. Fica no projeto, que outras pessoas leem: nunca use uma \
                 de verdade.",
            ),
            t.ink_faint,
        );
        done
    }

    /// The browser of the bench: a path to open, and what came of it.
    fn opened(&mut self, ui: &mut Ui, t: Tokens, air: &Air, standing: &Standing) -> Option<Done> {
        let title = tr("A page of the board", "Uma página da placa");
        ui.label(theme::section(t, title));
        let Standing::In(ip) = standing else {
            let nothing = tr(
                "Once the board is in the network, the pages it serves are opened here.",
                "Quando a placa estiver na rede, as páginas que ela serve abrem aqui.",
            );
            say(ui, nothing, t.ink_dim);
            return None;
        };
        let host = address(*ip);
        let mut goes = None;
        let path = self.path.get_or_insert_with(|| "/".to_owned());
        say(ui, &format!("http://{host}"), t.ink_dim);
        let name = tr("Path of the page", "Caminho da página");
        let (_, entered) = bare(ui, t, name, path, "/");
        let open = theme::button(ui, icon::SEARCH, tr("Open", "Abrir"), t.ink);
        if entered || open.clicked() {
            if !path.starts_with('/') {
                path.insert(0, '/');
            }
            goes = Some(OnAir::open(path));
        }
        if let Some(last) = air.network().opened().back() {
            goes = self.page(ui, t, last, &host).or(goes);
        }
        if let Some(OnAir::Open { path, .. }) = &goes {
            self.path = Some(path.clone());
        }
        goes.map(Done::Do)
    }

    /// What was opened last.
    fn page(&mut self, ui: &mut Ui, t: Tokens, last: &Opened, host: &str) -> Option<OnAir> {
        let (method, path) = (&last.asked.method, &last.asked.path);
        let (told, ink) = match last.went {
            Went::Waiting => (
                tr("no answer yet", "ainda sem resposta").to_owned(),
                t.ink_dim,
            ),
            Went::Answered if last.status < 400 => (last.status.to_string(), t.ok),
            Went::Answered => (last.status.to_string(), t.warn),
            Went::Refused => (
                tr(
                    "refused: the program does not listen on that port yet",
                    "recusada: o programa ainda não escuta nessa porta",
                )
                .to_owned(),
                t.warn,
            ),
            Went::Silent => (
                tr(
                    "nobody answered: the program is busy, or gone",
                    "ninguém respondeu: o programa está ocupado, ou saiu",
                )
                .to_owned(),
                t.warn,
            ),
            Went::Broken => (
                tr(
                    "the connection ended before the page did",
                    "a conexão acabou antes da página",
                )
                .to_owned(),
                t.warn,
            ),
            Went::Nonsense => (
                tr(
                    "what came is no answer of HTTP",
                    "o que veio não é uma resposta de HTTP",
                )
                .to_owned(),
                t.warn,
            ),
        };
        say(ui, &format!("{method} {path} · {told}"), ink);
        if last.went != Went::Answered {
            return None;
        }
        let text = String::from_utf8_lossy(&last.content);
        if !is_page(last, &text) {
            let text: String = text.chars().take(LONGEST).collect();
            let text = RichText::new(text).font(FontId::monospace(11.5));
            ui.add(egui::Label::new(text.color(t.ink)).wrap());
            return None;
        }
        if self.read.as_ref().is_none_or(|(of, _)| *of != last.number) {
            self.read = Some((last.number, Page::read(&text)));
            self.filled.clear();
        }
        let (_, page) = self.read.as_ref()?;
        let mut goes = None;
        let frame = egui::Frame::new()
            .fill(t.inset)
            .corner_radius(8)
            .inner_margin(10);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !page.title.is_empty() {
                ui.label(theme::section(t, &page.title));
            }
            for (n, line) in page.lines.iter().enumerate() {
                ui.push_id(n, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                        for (n, piece) in line.iter().enumerate() {
                            let filled = &mut self.filled;
                            let go = ui.push_id(n, |ui| draw(ui, t, piece, page, filled, path));
                            goes = go.inner.or(goes.take());
                        }
                    });
                });
            }
        });
        if page.has_scripts {
            let told = tr(
                "This page has scripts, and they do not run here.",
                "Esta página tem scripts, e eles não rodam aqui.",
            );
            say(ui, told, t.ink_faint);
        }
        match goes? {
            Goes::To(to) => html::path(path, &to, host).map(|path| OnAir::open(&path)),
            Goes::Send(form, pressed) => {
                let all = self.sent(form, pressed);
                let form = self.read.as_ref()?.1.forms.get(form)?;
                let path = html::path(path, &form.to, host)?;
                let content = html::sent(&all);
                if form.is_post {
                    return Some(OnAir::Open {
                        method: "POST".to_owned(),
                        port: 80,
                        path,
                        content,
                    });
                }
                let path = path.split('?').next().unwrap_or_default();
                Some(OnAir::open(&format!("{path}?{content}")))
            }
        }
    }

    /// What a form says when it is sent: each field as it was filled in, or as
    /// it came.
    fn sent(&self, form: usize, pressed: (String, String)) -> Vec<(String, String)> {
        let Some((_, page)) = &self.read else {
            return Vec::new();
        };
        let mut all = page
            .forms
            .get(form)
            .map_or(Vec::new(), |one| one.hidden.clone());
        for piece in page.lines.iter().flatten() {
            let filled = |name: &String| self.filled.get(&(form, name.clone())).cloned();
            match piece {
                Piece::Field {
                    form: of,
                    name,
                    value,
                } if *of == form => {
                    let value = filled(name).unwrap_or_else(|| value.clone());
                    all.push((name.clone(), value));
                }
                Piece::Tick {
                    form: of,
                    name,
                    value,
                    is_on,
                } if *of == form => {
                    let now = filled(name);
                    if now.map_or(*is_on, |now| now == *value) {
                        all.push((name.clone(), value.clone()));
                    }
                }
                _ => {}
            }
        }
        all.push(pressed);
        all
    }

    /// What the program asked the server of the bench for, and what it answers.
    fn asked(&mut self, ui: &mut Ui, t: Tokens, network: &Wireless, air: &Air) -> Option<Done> {
        let title = tr("What the board asks for", "O que a placa pede");
        ui.label(theme::section(t, title));
        let asked = air.network().web().requests();
        if asked.is_empty() {
            let nothing = tr(
                "Every name of the Internet leads here: a program that asks \
                 http://api.example.com/weather for something gets the page /weather, when there \
                 is one.",
                "Todo nome da Internet traz pra cá: um programa que pede algo a \
                 http://api.example.com/weather recebe a página /weather, quando há uma.",
            );
            say(ui, nothing, t.ink_dim);
        }
        for (n, one) in asked.iter().rev().take(SHOWN).enumerate() {
            let host = one.header("Host").unwrap_or_default();
            let line = format!("{} {host}{} · {}", one.method, one.path, one.status);
            let is_lost = one.status == 404;
            say(ui, &line, if is_lost { t.warn } else { t.ink });
            let path = one.path.split('?').next().unwrap_or_default();
            let has = network.pages.iter().any(|page| page.path == path);
            if is_lost && !has {
                let name = tr("Write its answer", "Escrever a resposta");
                let button = ui.push_id(n, |ui| theme::button(ui, icon::PLUS, name, t.ink));
                if button.inner.clicked() {
                    self.writing = Some((empty(path), None));
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            for page in &network.pages {
                let writing = self.writing.as_ref().and_then(|(_, was)| was.as_ref());
                let is_open = writing == Some(&page.path);
                if theme::chip(ui, &page.path, is_open, None).clicked() {
                    self.writing = (!is_open).then(|| (page.clone(), Some(page.path.clone())));
                }
            }
            let name = tr("New answer", "Resposta nova");
            if theme::button(ui, icon::PLUS, name, t.ink).clicked() {
                self.writing = Some((empty("/"), None));
            }
        });
        self.write(ui, t, network)
    }

    /// The page that is being written for the server of the bench.
    fn write(&mut self, ui: &mut Ui, t: Tokens, network: &Wireless) -> Option<Done> {
        let (page, was) = self.writing.as_mut()?;
        named(ui, t, tr("Path", "Caminho"), &mut page.path, "/weather");
        let name = tr("What it answers", "O que responde");
        let frame = egui::Frame::new()
            .fill(t.inset)
            .corner_radius(8)
            .inner_margin(10);
        frame.show(ui, |ui| {
            let hint = RichText::new("{\"celsius\": 21}").color(t.ink_faint);
            let edit = TextEdit::multiline(&mut page.content)
                .id_salt("what a page answers")
                .font(FontId::monospace(12.0))
                .hint_text(hint)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO);
            let edit = ui.add(edit);
            edit.widget_info(|| WidgetInfo::labeled(egui::Role::TextInput, true, name));
        });
        let mut done = None;
        let mut closes = false;
        ui.horizontal(|ui| {
            if theme::main_word(ui, tr("Keep", "Guardar")).clicked() {
                let mut now = network.clone();
                let old = was.clone().unwrap_or_else(|| page.path.clone());
                match now.pages.iter_mut().find(|known| known.path == old) {
                    Some(known) => *known = page.clone(),
                    None => now.pages.push(page.clone()),
                }
                done = Some(Done::Set(now));
            }
            let close = tr("Cancel", "Cancelar");
            closes = theme::button(ui, icon::CLOSE, close, t.ink).clicked();
            if let Some(was) = was {
                let name = tr("Take it away", "Tirar");
                if theme::button(ui, icon::TRASH, name, t.danger).clicked() {
                    let mut now = network.clone();
                    now.pages.retain(|page| page.path != *was);
                    done = Some(Done::Set(now));
                }
            }
        });
        if closes {
            self.writing = None;
        }
        done
    }

    /// What was said on the broker, and something to say there.
    fn said(&mut self, ui: &mut Ui, t: Tokens, air: &Air) -> Option<Done> {
        ui.label(theme::section(t, "MQTT"));
        let messages = air.network().broker().messages();
        if messages.is_empty() {
            let nothing = tr(
                "Every name leads to a broker too, on port 1883. What is published on it is told \
                 here.",
                "Todo nome também traz a um broker, na porta 1883. O que é publicado nele aparece \
                 aqui.",
            );
            say(ui, nothing, t.ink_dim);
        }
        for one in messages.iter().rev().take(SHOWN) {
            let content = String::from_utf8_lossy(&one.content);
            let content: String = content.chars().take(200).collect();
            // What the bench said is dimmer than what the program did.
            let ink = if one.from.is_empty() {
                t.ink_dim
            } else {
                t.ink
            };
            say(ui, &format!("{} = {content}", one.topic), ink);
        }
        named(ui, t, tr("Topic", "Tópico"), &mut self.topic, "home/light");
        let name = tr("Message", "Mensagem");
        let (_, entered) = named(ui, t, name, &mut self.message, "on");
        let publish = theme::button(ui, icon::SHARE, tr("Publish", "Publicar"), t.ink);
        (entered || publish.clicked()).then(|| {
            Done::Do(OnAir::Publish {
                topic: self.topic.clone(),
                content: self.message.clone(),
                kept: false,
            })
        })
    }
}

fn empty(path: &str) -> Served {
    Served {
        path: path.to_owned(),
        content: String::new(),
        status: 200,
    }
}

/// Whether it is a page to be read, and not a text or JSON.
fn is_page(last: &Opened, text: &str) -> bool {
    match last.header("Content-Type") {
        Some(kind) => kind.to_ascii_lowercase().contains("html"),
        None => text.trim_start().starts_with('<'),
    }
}

/// How the program is doing with the network, in words, and their ink.
fn told(standing: &Standing, network: &Wireless) -> (String, fn(Tokens) -> egui::Color32) {
    let name = &network.name;
    let dim: fn(Tokens) -> egui::Color32 = |t| t.ink_dim;
    let said = |english, portuguese| tr(english, portuguese).replace("{name}", name);
    match standing {
        Standing::Off => (said("The network is off.", "A rede está desligada."), dim),
        Standing::In(ip) => (
            format!(
                "{} {}.",
                said("The board is in {name}, at", "A placa está em {name}, em"),
                address(*ip)
            ),
            |t| t.ok,
        ),
        Standing::Joining => (
            said(
                "The board is joining {name}.",
                "A placa está entrando em {name}.",
            ),
            dim,
        ),
        Standing::Looking if network.password.is_none() => (
            said(
                "The program looks for {name}. If it does not get in, it has a password: write it \
                 below.",
                "O programa procura {name}. Se não entrar, é porque ele tem uma senha: escreva-a \
                 abaixo.",
            ),
            dim,
        ),
        Standing::Looking => (
            said(
                "The program looks for {name}.",
                "O programa procura {name}.",
            ),
            dim,
        ),
        Standing::Elsewhere(other) => (
            format!(
                "{} {other}.",
                said(
                    "This network is {name}, and the program looks for",
                    "Esta rede é {name}, e o programa procura"
                )
            ),
            dim,
        ),
        Standing::WrongPassword => (
            said(
                "The program has another password than {name}.",
                "O programa tem uma senha diferente da de {name}.",
            ),
            dim,
        ),
        Standing::Refused if network.password.is_none() => (
            said(
                "The program has a password, and {name} is open: write it below.",
                "O programa tem uma senha, e {name} é aberta: escreva-a abaixo.",
            ),
            dim,
        ),
        Standing::Refused => (
            said(
                "The program asked to join {name} in a way it does not have.",
                "O programa pediu para entrar em {name} de um jeito que ela não tem.",
            ),
            dim,
        ),
        Standing::Quiet => (
            said(
                "The program has looked for no network yet.",
                "O programa ainda não procurou uma rede.",
            ),
            dim,
        ),
    }
}

/// What a press on a page asks for.
enum Goes {
    To(String),
    /// A form, and what the button says of itself.
    Send(usize, (String, String)),
}

/// Something on a line of a page.
fn draw(
    ui: &mut Ui,
    t: Tokens,
    piece: &Piece,
    page: &Page,
    filled: &mut BTreeMap<(usize, String), String>,
    path: &str,
) -> Option<Goes> {
    match piece {
        Piece::Words { text, is_strong } => {
            let font = if *is_strong {
                theme::bold(13.0)
            } else {
                theme::regular(12.5)
            };
            ui.add(egui::Label::new(RichText::new(text).font(font).color(t.ink)).wrap());
            None
        }
        Piece::Link { text, to } => {
            let link = ui.push_id(path, |ui| theme::chip(ui, text, false, None));
            link.inner.clicked().then(|| Goes::To(to.clone()))
        }
        Piece::Field { form, name, value } => {
            let now = filled
                .entry((*form, name.clone()))
                .or_insert_with(|| value.clone());
            let (_, entered) = bare(ui, t, name, now, "");
            let is_alone = page.forms.get(*form).is_some();
            (entered && is_alone).then(|| Goes::Send(*form, (String::new(), String::new())))
        }
        Piece::Tick {
            form,
            name,
            value,
            is_on,
        } => {
            let key = (*form, name.clone());
            let is = filled.get(&key).map_or(*is_on, |now| now == value);
            let mark = if is { "✓" } else { " " };
            if theme::chip(ui, mark, is, None).clicked() {
                let now = if is { String::new() } else { value.clone() };
                filled.insert(key, now);
            }
            None
        }
        Piece::Send {
            form,
            text,
            name,
            value,
        } => {
            let send = theme::chip(ui, text, true, None);
            let said = (name.clone(), value.clone());
            send.clicked().then_some(Goes::Send(*form, said))
        }
    }
}

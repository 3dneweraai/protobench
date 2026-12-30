//! What the window tells `protobench-report`, for when something breaks:
//! what it runs on, what the person does, by names written here, and what is
//! private and is to be taken out of any report. Nothing is sent from here.

use std::collections::BTreeSet;

use eframe::{
    egui::{Id, InputState, Key, Order, Ui},
    egui_wgpu::RenderState,
};
use protobench_project::{Kind, Part, Project};
use protobench_report::{Facts, Recorder};
use protobench_view::Thing;

use crate::{
    app::{App, Carry},
    text,
};

/// The commit this was built from, when whoever built it said so. GitHub
/// Actions says it by itself.
const COMMIT: &str = match (option_env!("PROTOBENCH_COMMIT"), option_env!("GITHUB_SHA")) {
    (Some(commit), _) | (None, Some(commit)) => commit,
    (None, None) => "",
};

/// More changes to the circuit at once than this are another circuit.
const MANY: usize = 8;

/// How many words of the person are remembered: many projects of them.
const WORDS: usize = 4_000;

/// What a click can land on, by the name of its area, and what it is called
/// in a report.
const PLACES: [(&str, &str); 23] = [
    ("title", "the title bar"),
    ("transport", "the bar of the run"),
    ("tools", "the tools"),
    ("files", "the files"),
    ("schematic", "the schematic"),
    ("list", "the list of parts"),
    ("part card", "the list of parts"),
    ("part guide", "the guide of a part"),
    ("inspector", "the inspector"),
    ("inside", "the inside of the chip"),
    ("shopping", "the shopping list"),
    ("board", "the real board"),
    ("monitor", "the serial monitor"),
    ("scope", "the oscilloscope"),
    ("company", "the assistants"),
    ("gate", "the gate"),
    ("visited", "the project being visited"),
    ("visit transport", "the bar of the run"),
    ("visit connect", "the gate"),
    ("versions", "the history"),
    ("asking the name of a version", "the history"),
    ("the version looked at", "the version looked at"),
    ("the clock of the version", "the bar of the run"),
];

/// The keys that do something in the window when nothing is being typed. Any
/// other is not told.
const KEYS: [Key; 25] = [
    Key::Space,
    Key::Escape,
    Key::Delete,
    Key::Backspace,
    Key::Slash,
    Key::F1,
    Key::F2,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::B,
    Key::E,
    Key::F,
    Key::H,
    Key::I,
    Key::K,
    Key::L,
    Key::O,
    Key::P,
    Key::R,
    Key::S,
    Key::U,
    Key::V,
    Key::Y,
    Key::Z,
];

/// What the window was like in the last frame, to tell what changed.
#[derive(Debug)]
pub(crate) struct Trail {
    pub(crate) recorder: Recorder,
    /// Every word of the person's own that was seen so far, still there or
    /// not: a fault can tell of what is there no more.
    words: BTreeSet<String>,
    /// What is in the fields where something private may be being typed.
    typed: [String; 4],
    was: Option<Standing>,
    /// The project whose changes were told of last.
    project: Option<Project>,
}

/// How the window is.
#[derive(Debug, Clone, PartialEq)]
struct Standing {
    shows: [(&'static str, bool); 15],
    runs: bool,
    broke: bool,
    connected: bool,
    speed: f64,
    selected: Option<(&'static str, &'static str)>,
    in_hand: Option<&'static str>,
}

impl Trail {
    /// The trail of a window that is about to open.
    pub(crate) fn new(gpu: &RenderState) -> Self {
        let on = if cfg!(target_arch = "wasm32") {
            "web"
        } else {
            "desktop"
        };
        Self {
            recorder: recorder(gpu.adapter.get_info().name, on),
            words: own().into_iter().collect(),
            typed: Default::default(),
            was: None,
            project: None,
        }
    }

    fn note(&self, what: &'static str, which: &'static str) {
        self.recorder.note(what, which);
    }
}

/// What keeps what goes in a report, knowing what this is and runs on and who
/// the person is on this computer.
pub(crate) fn recorder(gpu: String, on: &str) -> Recorder {
    let recorder = Recorder::new(facts(gpu, on));
    recorder.hide(own());
    // Asking the system what it is can take a moment, and nobody waits.
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    {
        let recorder = recorder.clone();
        std::thread::spawn(move || {
            let version = system_version();
            recorder.learn(|facts| facts.system_version = version);
        });
    }
    recorder
}

/// What this is and what it runs on, as far as that is known at once.
fn facts(gpu: String, on: &str) -> Facts {
    let mut facts = Facts {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        commit: COMMIT.to_owned(),
        on: on.to_owned(),
        gpu,
        ..Facts::default()
    };
    #[cfg(target_arch = "wasm32")]
    {
        let window = web_sys::window();
        let agent = window.and_then(|window| window.navigator().user_agent().ok());
        let agent = agent.unwrap_or_default();
        system_of(&agent).clone_into(&mut facts.system);
        let (browser, version) = browser_of(&agent);
        browser.clone_into(&mut facts.browser);
        version.clone_into(&mut facts.browser_version);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let system = match std::env::consts::OS {
            "linux" => "Linux",
            "macos" => "macOS",
            "windows" => "Windows",
            other => other,
        };
        system.clone_into(&mut facts.system);
    }
    facts
}

/// The browser that says this of itself, and the first number of its version.
/// The rest of what it says would tell one person from another.
#[cfg(any(target_arch = "wasm32", test))]
fn browser_of(agent: &str) -> (&'static str, &str) {
    // Most say they are Chrome or Safari besides what they are.
    let ways = [
        ("Edg/", "Edge"),
        ("EdgA/", "Edge"),
        ("OPR/", "Opera"),
        ("SamsungBrowser/", "Samsung Internet"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Version/", "Safari"),
    ];
    let found = ways.iter().find_map(|(mark, name)| {
        let (_, rest) = agent.split_once(*mark)?;
        let end = rest.find(|c: char| !c.is_ascii_digit());
        Some((*name, &rest[..end.unwrap_or(rest.len())]))
    });
    found.unwrap_or(("", ""))
}

/// The system a browser says it is on.
#[cfg(any(target_arch = "wasm32", test))]
fn system_of(agent: &str) -> &'static str {
    let ways = [
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iOS"),
        ("Windows", "Windows"),
        ("Mac OS X", "macOS"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ];
    let found = ways.iter().find(|(mark, _)| agent.contains(*mark));
    found.map_or("", |(_, name)| *name)
}

/// The version of the system, as it tells it.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn system_version() -> String {
    #[cfg(windows)]
    let said = {
        use std::os::windows::process::CommandExt;
        /// So that no black window flashes: `CREATE_NO_WINDOW`.
        const UNSEEN: u32 = 0x0800_0000;
        let mut ask = std::process::Command::new("cmd");
        let said = ask.args(["/c", "ver"]).creation_flags(UNSEEN).output();
        said.map(|said| String::from_utf8_lossy(&said.stdout).into_owned())
    };
    #[cfg(target_os = "macos")]
    let said = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist");
    #[cfg(not(any(windows, target_os = "macos")))]
    let said = std::fs::read_to_string("/etc/os-release");
    version_in(&said.unwrap_or_default())
}

/// The version in what a system says of itself: the name and the number of a
/// Linux in `os-release`, the number in the property list of a Mac, or the
/// one Windows answers to `ver`.
#[cfg(not(target_arch = "wasm32"))]
fn version_in(said: &str) -> String {
    let named = |name: &str| {
        let mut lines = said.lines();
        let value = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix('='))?;
        Some(value.trim_matches('"').to_owned())
    };
    if let Some(name) = named("NAME") {
        let number = named("VERSION_ID").unwrap_or_default();
        return format!("{name} {number}").trim_end().to_owned();
    }
    let said = said
        .split_once("ProductVersion</key>")
        .map_or(said, |(_, rest)| rest);
    let not_a_number = |c: char| !c.is_ascii_digit() && c != '.';
    let number = said
        .split(not_a_number)
        .find(|piece| piece.contains('.') && piece.starts_with(|c: char| c.is_ascii_digit()));
    number.unwrap_or_default().to_owned()
}

/// Who the person is on this computer: their folder and their name.
fn own() -> Vec<String> {
    let names = ["HOME", "USERPROFILE", "USER", "USERNAME"];
    let own = names.iter().filter_map(|name| std::env::var(name).ok());
    own.collect()
}

/// What a kind of part is called in a report, and in a project file.
fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Resistor { .. } => "resistor",
        Kind::Led { .. } => "led",
        Kind::Button => "button",
        Kind::Diode => "diode",
        Kind::Switch { .. } => "switch",
        Kind::LightSensor { .. } => "light_sensor",
        Kind::Buzzer => "buzzer",
        Kind::PassiveBuzzer => "passive_buzzer",
        Kind::Potentiometer { .. } => "potentiometer",
        Kind::Capacitor { .. } => "capacitor",
        Kind::Electrolytic { .. } => "electrolytic",
        Kind::Transistor => "transistor",
        Kind::TemperatureSensor { .. } => "temperature_sensor",
        Kind::DistanceSensor { .. } => "distance_sensor",
        Kind::MotionSensor { .. } => "motion_sensor",
        Kind::RgbLed => "rgb_led",
        Kind::SevenSegment => "seven_segment",
        Kind::Servo => "servo",
        Kind::Motor => "motor",
        Kind::Relay => "relay",
        Kind::Lcd => "lcd",
        Kind::ShiftRegister => "shift_register",
        Kind::Oled => "oled",
        Kind::Encoder { .. } => "encoder",
        Kind::Keypad => "keypad",
        Kind::Ws2812 => "ws2812",
        Kind::Dht11 { .. } => "dht11",
        Kind::Dht22 { .. } => "dht22",
    }
}

/// What was done to a project to make it the other, each thing as what was
/// done and to which kind of part.
fn done(before: &Project, after: &Project) -> Vec<(&'static str, &'static str)> {
    let changes = before.changes(after);
    let mut done = Vec::new();
    let circuit = [&changes.added, &changes.removed].map(Vec::len);
    let wires = changes.wired.len() + changes.unwired.len();
    if circuit.iter().sum::<usize>() + wires > MANY {
        return vec![("put another circuit on the bench", "")];
    }
    let kind = |project: &Project, id: &String| project.part(id).map(|part| word(part.kind));
    for id in &changes.added {
        done.push(("placed a part", kind(after, id).unwrap_or_default()));
    }
    for id in &changes.removed {
        done.push(("took a part away", kind(before, id).unwrap_or_default()));
    }
    for id in changes.changed.iter().take(MANY) {
        if let (Some(was), Some(is)) = (before.part(id), after.part(id)) {
            done.push((changed(was, is), word(is.kind)));
        }
    }
    done.extend(changes.wired.iter().map(|_| ("added a wire", "")));
    done.extend(changes.unwired.iter().map(|_| ("took a wire away", "")));
    if before.name != after.name {
        done.push(("gave the project a name", ""));
    }
    if before.breadboard != after.breadboard {
        let what = if after.breadboard {
            "put the breadboard on the desk"
        } else {
            "took the breadboard away"
        };
        done.push((what, ""));
    }
    done
}

/// What is different in a part.
fn changed(was: &Part, is: &Part) -> &'static str {
    if was.kind != is.kind {
        "changed a part"
    } else if !was.is_placed_as(is) {
        "moved a part"
    } else if was.locked != is.locked {
        if is.locked {
            "locked a part"
        } else {
            "unlocked a part"
        }
    } else {
        "gave a part a name"
    }
}

/// What a person called something on purpose: `R1` is no such name.
fn is_a_name(id: &str) -> bool {
    let number = id.trim_start_matches(|c: char| c.is_ascii_uppercase());
    number.is_empty() || number.chars().any(|c| !c.is_ascii_digit())
}

/// All that a project says in the person's own words.
fn words_of(project: &Project) -> Vec<String> {
    let mut words = vec![project.name.clone(), project.firmware.clone()];
    words.extend(
        [&project.author, &project.source]
            .into_iter()
            .flatten()
            .cloned(),
    );
    if let Some(at) = &project.repository {
        words.push(at.clone());
        words.extend(at.split('/').map(str::to_owned));
    }
    for part in &project.parts {
        words.extend(part.name.clone());
        words.extend(Some(part.id.clone()).filter(|id| is_a_name(id)));
    }
    words
}

/// The keys pressed now that do something, and whether with Ctrl or Command.
fn keys(input: &InputState) -> Vec<(&'static str, &'static str)> {
    let all = KEYS.into_iter().filter(|key| input.key_pressed(*key));
    let held = if input.modifiers.command {
        "pressed Ctrl or Command and"
    } else {
        "pressed"
    };
    all.map(|key| (held, key.name())).collect()
}

impl App {
    /// Tells what the person does as this frame starts, and what the last one
    /// made of it. What they do is told before it is done: it may be what
    /// breaks something.
    pub(crate) fn trail_frame(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        self.trail_words(None);
        let project = &self.sim.opened.project;
        if let Some(before) = &self.trail.project
            && before != project
        {
            for (what, which) in done(before, project) {
                self.trail.note(what, which);
            }
        }
        if self.trail.project.as_ref() != Some(project) {
            self.trail.project = Some(project.clone());
        }
        self.trail_standing();
        let size = ui.max_rect().size();
        // A window is a few thousand points wide at most, and never negative.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let size = [size.x, size.y].map(|side| side.round().clamp(0.0, 99_999.0) as u32);
        self.trail.recorder.learn(|facts| {
            facts.window = size;
            text::language().code().clone_into(&mut facts.language);
        });

        let pressed = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()));
        if let Some(at) = pressed {
            // The bench is under everything, on the layer of the window itself.
            let over = ctx.layer_id_at(at);
            let on = match over.filter(|layer| layer.order != Order::Background) {
                None => "the bench",
                Some(layer) => {
                    let mut places = PLACES.iter();
                    let place = places.find(|(area, _)| Id::unique(*area) == layer.id);
                    place.map_or("a menu or a window", |(_, name)| *name)
                }
            };
            self.trail.note("clicked on", on);
        }
        // What is typed is nobody's business.
        if !self.typing && !ctx.egui_wants_keyboard_input() {
            for (what, which) in ui.input(keys) {
                self.trail.note(what, which);
            }
        }
    }

    /// Another project is about to be put on the bench.
    pub(crate) fn trail_change(&mut self, after: &Project) {
        self.reports_change(after);
        self.trail_words(Some(after));
        for (what, which) in done(&self.sim.opened.project, after) {
            self.trail.note(what, which);
        }
        self.trail.project = Some(after.clone());
    }

    /// Says what is private now, and in a project that is about to come.
    fn trail_words(&mut self, coming: Option<&Project>) {
        let mut words = words_of(&self.sim.opened.project);
        words.extend(coming.map(words_of).unwrap_or_default());
        if let Some(account) = &self.github.account {
            words.extend([account.login.clone(), account.token.clone()]);
            words.extend(account.refresh.clone());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(file) = &self.file {
            let path = std::path::Path::new(&file.key);
            let name = |part: Option<&std::ffi::OsStr>| Some(part?.to_str()?.to_owned());
            words.push(file.key.clone());
            words.extend(name(path.file_name()));
            words.extend(name(path.file_stem()));
        }
        if self.history.sheet.open || self.history.looked_at().is_some() {
            let reader = &self.history.reader;
            words.extend(reader.projects().flat_map(words_of));
            words.extend(reader.said());
        }
        let naming = self.history.sheet.naming();
        let typed = [&self.github.token, &self.query, &self.talk.line];
        let [token, query, line] = typed.map(Clone::clone);
        let typed = [token, query, line, naming.to_owned()];
        let trail = &mut self.trail;
        let is_new = words.iter().any(|word| !trail.words.contains(word));
        if !is_new && typed == trail.typed {
            return;
        }
        if trail.words.len() > WORDS {
            trail.words = own().into_iter().collect();
        }
        trail.words.extend(words);
        trail.typed = typed;
        let all = trail.words.iter().chain(&trail.typed);
        trail.recorder.hide(all.cloned().collect());
    }

    /// Tells what is not as it was in the last frame.
    fn trail_standing(&mut self) {
        let project = &self.sim.opened.project;
        let part = |n: usize| project.parts.get(n).map_or("", |part| word(part.kind));
        let selected = self.asked.map(|thing| match thing {
            Thing::Part(n) | Thing::Leg { part: n, .. } => ("selected a part", part(n)),
            Thing::Wire(_) => ("selected a wire", ""),
            Thing::Pin(_) | Thing::OtherPin(_) => ("selected a pin", ""),
            Thing::Hole(_) | Thing::Breadboard => ("selected the breadboard", ""),
            _ => ("selected the board", ""),
        });
        let is = Standing {
            shows: [
                ("the files", self.files.open),
                ("the schematic", self.diagram.open),
                ("the serial monitor", self.talk.open),
                ("the oscilloscope", self.scope.open),
                ("the inside of the chip", self.inside.open),
                ("the shopping list", self.shopping.open),
                ("the real board", self.board.open),
                ("the projects", self.projects.open),
                ("the history", self.history.sheet.open),
                ("an older version", self.history.looked_at().is_some()),
                ("the list of parts", self.listed),
                ("the inspector", self.inspecting),
                ("the labels", self.shown.labels),
                ("the current", self.shown.current),
                ("the sound", !self.muted),
            ],
            runs: self.sim.running,
            broke: self.sim.error.is_some(),
            connected: self.github.account.is_some(),
            speed: self.sim.speed,
            selected,
            in_hand: self.carry.as_ref().map(|carry| match carry {
                Carry::Part { kind, .. } => word(*kind),
                Carry::Wire { .. } => "wire",
                Carry::Several(_) => "several parts",
                Carry::Copies(_) => "copies of parts",
            }),
        };
        if let Some(was) = &self.trail.was {
            for (what, which) in differs(was, &is) {
                self.trail.note(what, which);
            }
        }
        self.trail.was = Some(is);
    }
}

/// What it takes for a window to go from one to the other.
fn differs(was: &Standing, is: &Standing) -> Vec<(&'static str, &'static str)> {
    let mut all = Vec::new();
    if let Some(kind) = is.in_hand.filter(|_| is.in_hand != was.in_hand) {
        all.push(("took in hand", kind));
    }
    if let Some(selected) = is.selected.filter(|_| is.selected != was.selected) {
        all.push(selected);
    }
    for ((name, before), (_, now)) in was.shows.iter().zip(&is.shows) {
        if before != now {
            all.push((if *now { "opened" } else { "closed" }, *name));
        }
    }
    if was.connected != is.connected {
        let what = if is.connected {
            "connected an account"
        } else {
            "disconnected the account"
        };
        all.push((what, ""));
    }
    if was.speed.to_bits() != is.speed.to_bits() {
        all.push(("changed the pace", ""));
    }
    if was.runs != is.runs {
        all.push((
            if is.runs {
                "started the run"
            } else {
                "paused the run"
            },
            "",
        ));
    }
    if is.broke && !was.broke {
        all.push(("the run stopped with an error", ""));
    }
    all
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers, Theme, vec2};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_project::Terminal;
    use protobench_report::{Broke, What};

    use super::*;
    use crate::{
        Opened,
        app::tests::{place, window},
        library,
        text::tr,
    };

    #[test]
    fn a_part_is_called_in_a_report_as_in_a_project() {
        for kind in library::kinds() {
            let written = serde_json::to_value(kind).unwrap();
            assert_eq!(written["kind"], word(kind));
        }
    }

    #[test]
    fn what_was_done_to_a_circuit_is_told_with_none_of_its_words() {
        let before = Opened::blink().unwrap().project;
        let told = |change: &dyn Fn(&mut Project)| {
            let mut after = before.clone();
            change(&mut after);
            done(&before, &after)
        };
        assert_eq!(told(&|_| {}), []);
        let add = |project: &mut Project| {
            let legs = project.loose(2);
            project.add_part(Kind::Buzzer, legs);
        };
        assert_eq!(told(&add), [("placed a part", "buzzer")]);
        let last = before.parts.len() - 1;
        let kind = word(before.parts[last].kind);
        assert_eq!(
            told(&|project| project.parts[last].name = Some("My secret".to_owned())),
            [("gave a part a name", kind)]
        );
        assert_eq!(
            told(&|project| project.parts[last].locked = true),
            [("locked a part", kind)]
        );
        assert_eq!(
            told(&|project| drop(project.wires.pop())),
            [("took a wire away", "")]
        );
        assert_eq!(
            told(&|project| "Mine".clone_into(&mut project.name)),
            [("gave the project a name", "")]
        );
        let many = |project: &mut Project| (0..=MANY).for_each(|_| add(project));
        assert_eq!(told(&many), [("put another circuit on the bench", "")]);
    }

    #[test]
    fn the_words_of_a_project_are_all_of_them_and_not_what_every_one_has() {
        let mut project = Opened::blink().unwrap().project;
        "Porch".clone_into(&mut project.name);
        project.author = Some("Ada".to_owned());
        project.source = Some("porch.c".to_owned());
        project.repository = Some("ada-l/porch-light".to_owned());
        project.parts[0].name = Some("Left lamp".to_owned());
        "lamp_two".clone_into(&mut project.parts[1].id);
        let words = words_of(&project);
        for word in [
            "Porch",
            "Ada",
            "porch.c",
            "ada-l",
            "porch-light",
            "ada-l/porch-light",
            "Left lamp",
            "lamp_two",
        ] {
            assert!(words.iter().any(|one| one == word), "{word}");
        }
        assert!(words.contains(&project.firmware));
        assert!(!words.contains(&project.parts[0].id), "{words:?}");
    }

    #[test]
    fn a_browser_is_told_by_its_name_and_first_number() {
        let chrome = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) \
                      Chrome/148.0.7778.96 Safari/537.36";
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like \
                    Gecko) Chrome/148.0.0.0 Safari/537.36 Edg/148.0.3967.54";
        let firefox = "Mozilla/5.0 (Android 16; Mobile; rv:150.0) Gecko/150.0 Firefox/150.0";
        let safari = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_1 like Mac OS X) \
                      AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.1 Mobile/15E148 \
                      Safari/604.1";
        for (agent, browser, system) in [
            (chrome, ("Chrome", "148"), "Linux"),
            (edge, ("Edge", "148"), "Windows"),
            (firefox, ("Firefox", "150"), "Android"),
            (safari, ("Safari", "19"), "iOS"),
            ("curl", ("", ""), ""),
        ] {
            assert_eq!(browser_of(agent), browser);
            assert_eq!(system_of(agent), system);
        }
    }

    #[test]
    fn a_system_says_its_version_in_its_own_way() {
        let linux = "PRETTY_NAME=\"Ubuntu 24.04.3 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\n";
        let mac = "<key>ProductName</key><string>macOS</string>\n\
                   <key>ProductVersion</key>\n<string>26.1</string>";
        for (said, version) in [
            (linux, "Ubuntu 24.04"),
            ("NAME=Arch\n", "Arch"),
            (mac, "26.1"),
            (
                "\r\nMicrosoft Windows [versão 10.0.26100.7462]\r\n",
                "10.0.26100.7462",
            ),
            ("", ""),
        ] {
            assert_eq!(version_in(said), version);
        }
    }

    /// The report there would be if something broke now.
    fn report(harness: &Harness<'static, App>) -> String {
        let app = harness.state();
        let broke = Broke {
            what: What::Stopped,
            message: "Porch light of ada is not at /home/ada/porch.json",
            is_written: false,
            place: None,
            trace: None,
        };
        app.trail.recorder.report([1; 16], &broke).text()
    }

    // A test runner on a pull request may have no GPU, so this waits to be
    // asked for, like the others that open a window.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_a_person_does_is_told_with_nothing_of_theirs() {
        let size = vec2(1360.0, 860.0);
        let mut harness = window(size, Theme::Dark);
        harness.run_steps(6);
        let led = Thing::Part(1);
        let at = place(&harness, led, size);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.run_steps(1);
        harness.drop_at(at);
        harness.run_steps(3);
        // A name of their own for it, typed.
        harness.key_press(Key::F2);
        harness.run_steps(3);
        harness.event(Event::Text("Porch light".to_owned()));
        harness.key_press(Key::Z);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        harness.key_press(Key::O);
        harness.run_steps(3);
        harness.key_press(Key::U);
        harness.run_steps(3);
        harness.key_press(Key::S);
        harness.run_steps(3);
        harness.get_by_label(tr("Pause", "Pausar")).click();
        harness.run_steps(3);
        let name = "Porch light";
        assert_eq!(
            harness.state().sim.opened.project.parts[1].name.as_deref(),
            Some(name)
        );
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        harness.run_steps(3);

        let told = report(&harness);
        for what in [
            "clicked on: the bench",
            "selected a part: led",
            "pressed: F2",
            "gave a part a name: led",
            "pressed: O",
            "opened: the oscilloscope",
            "pressed: U",
            "opened: the real board",
            "pressed: S",
            "opened: the schematic",
            "clicked on: the bar of the run",
            "paused the run",
            "pressed Ctrl or Command and: Z",
        ] {
            assert!(told.contains(what), "{what} is not in {told}");
        }
        // What was typed is not among the keys that were pressed.
        assert!(!told.contains("\"pressed: Z"), "{told}");
        let app = harness.state();
        let account = app.github.account.as_ref().unwrap();
        let project = &app.sim.opened.project;
        // Its name was taken back, and is as private as before.
        let taken = ["Porch light", "/home", "porch.json"].map(str::to_owned);
        let secrets = [&account.token, &project.name, &project.firmware];
        for secret in secrets.into_iter().chain(&taken) {
            assert!(!told.contains(secret.as_str()), "{secret} is in {told}");
        }
        assert!(told.contains("\"window\": \"1360x860\""), "{told}");
    }

    /// Whatever is there to hide, in the project on the bench and in the one
    /// that is about to come, is hidden before anything can break.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_that_breaks_as_it_opens_is_not_told_of_by_its_words() {
        let mut harness = window(vec2(1360.0, 860.0), Theme::Light);
        harness.run_steps(3);
        let mut coming = harness.state().sim.opened.project.clone();
        coming.parts[1].name = Some("Porch light".to_owned());
        coming.parts[1].legs[0] = Terminal::Digital(3);
        harness.state_mut().trail_change(&coming);
        let told = report(&harness);
        assert!(!told.contains("Porch light"), "{told}");
        assert!(told.contains("moved a part: led"), "{told}");
    }
}

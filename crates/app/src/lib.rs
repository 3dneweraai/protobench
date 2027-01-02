//! Protobench: the window, on a desktop or in a browser.

mod above;
mod accuracy;
mod again;
mod analyzer;
mod app;
mod arrange;
mod assembly;
mod assistant;
mod bars;
mod before;
mod bench;
mod board;
mod boards;
mod bundle;
mod callouts;
mod card;
mod carry;
mod choose;
mod code;
mod column;
#[cfg(not(target_arch = "wasm32"))]
mod company;
mod copies;
mod cures;
mod dated;
mod debug;
mod decode;
#[cfg(not(target_arch = "wasm32"))]
mod doctor;
#[cfg(test)]
mod espressif;
mod explain;
mod facing;
mod faults;
mod feature;
mod features;
mod files;
mod firmware;
#[cfg(not(target_arch = "wasm32"))]
mod fits;
#[cfg(not(target_arch = "wasm32"))]
mod follow;
mod gallery;
mod generator;
mod github;
mod guest;
mod guide;
mod hands;
mod history;
mod hurts;
mod inspect;
mod kept;
mod keys;
mod landing;
mod language;
#[cfg(not(target_arch = "wasm32"))]
mod lent;
mod libraries;
mod library;
mod listed;
#[cfg(not(target_arch = "wasm32"))]
mod live;
mod marks;
#[cfg(not(target_arch = "wasm32"))]
mod mcp;
mod menu;
mod monitor;
mod motion;
mod net;
#[cfg(test)]
mod newcomers;
mod newer;
mod notes;
mod overlay;
mod packs;
mod palette;
mod panels;
mod past;
mod pcb;
mod plot;
mod points;
#[cfg(not(target_arch = "wasm32"))]
mod ports;
mod preview;
mod problems;
mod projects;
mod reports;
mod run;
mod saves;
mod scenarios;
mod schematic;
mod scope;
mod select;
mod selftest;
#[cfg(any(test, target_arch = "wasm32"))]
mod sent;
mod sharing;
mod shelf;
mod shopping;
mod sides;
mod signal;
mod sim;
#[cfg(not(target_arch = "wasm32"))]
mod sketches;
mod sound;
mod spectrum;
#[cfg(any(test, target_arch = "wasm32"))]
mod stage;
mod states;
mod store;
mod text;
mod theme;
mod timeline;
mod together;
#[cfg(not(target_arch = "wasm32"))]
mod toolchain;
mod trail;
#[cfg(not(target_arch = "wasm32"))]
mod trials;
#[cfg(target_arch = "wasm32")]
mod tried;
mod versions;
mod visit;
#[cfg(target_arch = "wasm32")]
mod webports;
mod when;
mod why;
mod wifi;
mod wiring;
#[cfg(not(target_arch = "wasm32"))]
mod workshop;

use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Project, build, build_to_see};

pub use app::App;
pub use bundle::Bundle;
#[cfg(not(target_arch = "wasm32"))]
pub use doctor::doctor;
#[cfg(not(target_arch = "wasm32"))]
pub use mcp::serve;
#[cfg(not(target_arch = "wasm32"))]
pub use trials::trial;
#[cfg(not(target_arch = "wasm32"))]
pub use workshop::library;

/// A project that comes with Protobench.
#[derive(Debug)]
pub(crate) struct Example {
    /// What it is called, in English and in Portuguese.
    pub(crate) name: [&'static str; 2],
    /// And what it shows.
    pub(crate) about: [&'static str; 2],
    pub(crate) project: &'static str,
    /// The name its project gives the program, and the program.
    firmware: &'static str,
    hex: &'static str,
}

impl Example {
    /// What it is asked for by, in an address and by an assistant:
    /// `parking-sensor`.
    pub(crate) fn slug(&self) -> String {
        self.name[0].to_lowercase().replace(' ', "-")
    }

    /// What its folder and its files are called.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn called(&self) -> &'static str {
        self.firmware.trim_end_matches(".hex")
    }
}

/// The first is the one that opens by itself.
pub(crate) const EXAMPLES: [Example; 23] = [
    Example {
        name: ["Crossing", "Semáforo com pedestre"],
        about: [
            "Lights for cars and people, a button to cross, a buzzer, and a night mode",
            "Luzes pra carro e pedestre, botão pra atravessar, buzzer e modo noturno",
        ],
        project: include_str!("../../../examples/crossing/crossing.json"),
        firmware: "crossing.hex",
        hex: include_str!("../../../examples/crossing/crossing.hex"),
    },
    Example {
        name: ["Parking sensor", "Sensor de ré"],
        about: [
            "Measures how far the wall is: a digit, a color and beeps",
            "Mede a distância da parede: número, cor e apito",
        ],
        project: include_str!("../../../examples/parking/parking.json"),
        firmware: "parking.hex",
        hex: include_str!("../../../examples/parking/parking.hex"),
    },
    Example {
        name: ["Automatic fan", "Ventilador automático"],
        about: [
            "A motor that turns on with the heat, and a knob that turns a servo",
            "Um motor que liga com o calor, e um potenciômetro que gira o servo",
        ],
        project: include_str!("../../../examples/fan/fan.json"),
        firmware: "fan.hex",
        hex: include_str!("../../../examples/fan/fan.hex"),
    },
    Example {
        name: ["Turntable", "Mesa giratória"],
        about: [
            "Each press of a button takes a stepper motor a quarter of a turn on",
            "Cada toque num botão leva um motor de passo um quarto de volta adiante",
        ],
        project: include_str!("../../../examples/turntable/turntable.json"),
        firmware: "turntable.hex",
        hex: include_str!("../../../examples/turntable/turntable.hex"),
    },
    Example {
        name: ["Conveyor belt", "Esteira"],
        about: [
            "Each press of a button takes a belt 12 cm on, slowly at first and slowly at the end",
            "Cada toque num botão leva a esteira 12 cm adiante, começando e parando devagar",
        ],
        project: include_str!("../../../examples/conveyor/conveyor.json"),
        firmware: "conveyor.hex",
        hex: include_str!("../../../examples/conveyor/conveyor.hex"),
    },
    Example {
        name: ["Alarm clock", "Despertador"],
        about: [
            "The time and the date on a display, and a buzzer at seven until a button is pressed",
            "A hora e a data num display, e um buzzer às sete até alguém apertar um botão",
        ],
        project: include_str!("../../../examples/alarm/alarm.json"),
        firmware: "alarm.hex",
        hex: include_str!("../../../examples/alarm/alarm.hex"),
    },
    Example {
        name: ["Automatic light", "Luz automática"],
        about: [
            "A motion sensor and a relay turn on a lamp",
            "Um sensor de movimento e um relé acendem uma lâmpada",
        ],
        project: include_str!("../../../examples/nightlight/nightlight.json"),
        firmware: "nightlight.hex",
        hex: include_str!("../../../examples/nightlight/nightlight.hex"),
    },
    Example {
        name: ["Dimmer", "Luz com dimmer"],
        about: [
            "A knob dims an LED with PWM, and a button makes it breathe by itself",
            "Um potenciômetro regula o brilho do LED com PWM, e um botão faz ele respirar sozinho",
        ],
        project: include_str!("../../../examples/dimmer/dimmer.json"),
        firmware: "dimmer.hex",
        hex: include_str!("../../../examples/dimmer/dimmer.hex"),
    },
    Example {
        name: ["Filter", "Filtro"],
        about: [
            "A capacitor makes a steady voltage of a fast PWM: see it on the serial plotter",
            "Um capacitor faz uma tensão parada de um PWM rápido: veja no gráfico do monitor",
        ],
        project: include_str!("../../../examples/filter/filter.json"),
        firmware: "filter.hex",
        hex: include_str!("../../../examples/filter/filter.hex"),
    },
    Example {
        name: ["Lamp with a remote", "Luz com controle remoto"],
        about: [
            "An infrared receiver and its remote: press >|| to turn the lamp on, + and - to set it",
            "Um receptor infravermelho e seu controle: aperte >|| para acender, + e - para ajustar",
        ],
        project: include_str!("../../../examples/remote/remote.json"),
        firmware: "remote.hex",
        hex: include_str!("../../../examples/remote/remote.hex"),
    },
    Example {
        name: ["Level tray", "Bandeja nivelada"],
        about: [
            "A motion sensor feels its base tilt, and a servo turns the tray back",
            "Um sensor de movimento sente a base inclinar, e um servo gira a bandeja de volta",
        ],
        project: include_str!("../../../examples/level/level.json"),
        firmware: "level.hex",
        hex: include_str!("../../../examples/level/level.hex"),
    },
    Example {
        name: ["Talk", "Conversa"],
        about: [
            "The board says where its knob is, and turns a light on and off when told to, over serial",
            "A placa diz onde está o potenciômetro, e acende e apaga uma luz quando mandam, pela serial",
        ],
        project: include_str!("../../../examples/talk/talk.json"),
        firmware: "talk.hex",
        hex: include_str!("../../../examples/talk/talk.hex"),
    },
    Example {
        name: ["Thermometer", "Termômetro"],
        about: [
            "A display of two lines, over the two wires of I²C, shows how warm it is",
            "Um display de duas linhas, pelos dois fios do I²C, mostra a temperatura",
        ],
        project: include_str!("../../../examples/thermometer/thermometer.json"),
        firmware: "thermometer.hex",
        hex: include_str!("../../../examples/thermometer/thermometer.hex"),
    },
    Example {
        name: ["Plotter", "Gráfico na tela"],
        about: [
            "A small display of dots, over I²C, draws what a knob does as a line that runs",
            "Um display de pontos, por I²C, desenha o que o potenciômetro faz numa linha que corre",
        ],
        project: include_str!("../../../examples/plotter/plotter.json"),
        firmware: "plotter.hex",
        hex: include_str!("../../../examples/plotter/plotter.hex"),
    },
    Example {
        name: ["Weather", "Estação do tempo"],
        about: [
            "A sensor tells how warm and how damp the air is on one wire, a bit at a time",
            "Um sensor conta a temperatura e a umidade do ar por um fio só, um bit de cada vez",
        ],
        project: include_str!("../../../examples/weather/weather.json"),
        firmware: "weather.hex",
        hex: include_str!("../../../examples/weather/weather.hex"),
    },
    Example {
        name: ["Volume", "Volume"],
        about: [
            "A knob with no end takes a level up and down by clicks, and its button takes it to zero",
            "Um botão sem fim sobe e desce um nível aos cliques, e apertá-lo leva a zero",
        ],
        project: include_str!("../../../examples/volume/volume.json"),
        firmware: "volume.hex",
        hex: include_str!("../../../examples/volume/volume.hex"),
    },
    Example {
        name: ["Safe", "Cofre"],
        about: [
            "A keypad of 16 keys on 8 wires, scanned row by row, opens with the right four",
            "Um teclado de 16 teclas em 8 fios, varrido linha por linha, abre com as quatro certas",
        ],
        project: include_str!("../../../examples/safe/safe.json"),
        firmware: "safe.hex",
        hex: include_str!("../../../examples/safe/safe.hex"),
    },
    Example {
        name: ["Rainbow", "Arco-íris"],
        about: [
            "Eight lights of any color on one wire, told bit by bit in millionths of a second",
            "Oito luzes de qualquer cor num fio só, mandadas bit a bit em milionésimos de segundo",
        ],
        project: include_str!("../../../examples/rainbow/rainbow.json"),
        firmware: "rainbow.hex",
        hex: include_str!("../../../examples/rainbow/rainbow.hex"),
    },
    Example {
        name: ["Melody", "Melodia"],
        about: [
            "A buzzer with no beep of its own plays a tune: a timer gives it each note",
            "Um buzzer sem apito próprio toca uma música: um timer dá cada nota",
        ],
        project: include_str!("../../../examples/melody/melody.json"),
        firmware: "melody.hex",
        hex: include_str!("../../../examples/melody/melody.hex"),
    },
    Example {
        name: ["Running light", "Luz que corre"],
        about: [
            "Eight LEDs from three pins: a shift register takes each byte by SPI",
            "Oito LEDs com três pinos: um registrador de deslocamento recebe cada byte por SPI",
        ],
        project: include_str!("../../../examples/chaser/chaser.json"),
        firmware: "chaser.hex",
        hex: include_str!("../../../examples/chaser/chaser.hex"),
    },
    Example {
        name: ["Stored energy", "Energia guardada"],
        about: [
            "Hold the button to fill a capacitor, let go and it lights the LED by itself",
            "Segure o botão pra encher o capacitor, solte e ele acende o LED sozinho",
        ],
        project: include_str!("../../../examples/stored/stored.json"),
        firmware: "blink.hex",
        hex: include_str!("../../../examples/blink/blink.hex"),
    },
    Example {
        name: ["No breadboard", "Sem protoboard"],
        about: [
            "Parts lying on the desk, with wires from leg to leg and to the board",
            "Peças soltas na mesa, com fios de perna em perna e até a placa",
        ],
        project: include_str!("../../../examples/loose/loose.json"),
        firmware: "blink.hex",
        hex: include_str!("../../../examples/blink/blink.hex"),
    },
    Example {
        name: ["Blink with a button", "Pisca com botão"],
        about: [
            "The first program of everyone: an LED that blinks",
            "O primeiro programa de todo mundo: um LED que pisca",
        ],
        project: include_str!("../../../examples/blink/blink.json"),
        firmware: "blink.hex",
        hex: include_str!("../../../examples/blink/blink.hex"),
    },
];

/// What each program that comes with Protobench was made from, by the name
/// of what it compiles to.
pub(crate) const SOURCES: [(&str, &str); 21] = [
    ("blink.hex", include_str!("../../../examples/blink/blink.c")),
    (
        "crossing.hex",
        include_str!("../../../examples/crossing/crossing.c"),
    ),
    (
        "dimmer.hex",
        include_str!("../../../examples/dimmer/dimmer.c"),
    ),
    (
        "filter.hex",
        include_str!("../../../examples/filter/filter.c"),
    ),
    (
        "remote.hex",
        include_str!("../../../examples/remote/remote.c"),
    ),
    ("level.hex", include_str!("../../../examples/level/level.c")),
    ("fan.hex", include_str!("../../../examples/fan/fan.c")),
    (
        "turntable.hex",
        include_str!("../../../examples/turntable/turntable.c"),
    ),
    (
        "conveyor.hex",
        include_str!("../../../examples/conveyor/conveyor.c"),
    ),
    ("alarm.hex", include_str!("../../../examples/alarm/alarm.c")),
    (
        "nightlight.hex",
        include_str!("../../../examples/nightlight/nightlight.c"),
    ),
    (
        "parking.hex",
        include_str!("../../../examples/parking/parking.c"),
    ),
    ("talk.hex", include_str!("../../../examples/talk/talk.c")),
    (
        "thermometer.hex",
        include_str!("../../../examples/thermometer/thermometer.c"),
    ),
    (
        "chaser.hex",
        include_str!("../../../examples/chaser/chaser.c"),
    ),
    (
        "plotter.hex",
        include_str!("../../../examples/plotter/plotter.c"),
    ),
    (
        "weather.hex",
        include_str!("../../../examples/weather/weather.c"),
    ),
    (
        "volume.hex",
        include_str!("../../../examples/volume/volume.c"),
    ),
    ("safe.hex", include_str!("../../../examples/safe/safe.c")),
    (
        "rainbow.hex",
        include_str!("../../../examples/rainbow/rainbow.c"),
    ),
    (
        "melody.hex",
        include_str!("../../../examples/melody/melody.c"),
    ),
];

/// A program that does nothing, for a circuit that needs none: it jumps to
/// itself.
pub(crate) const IDLE: &str = ":02000000FFCF30\n:00000001FF\n";

/// A project and its program, ready to be put on the bench.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    /// The project.
    pub project: Project,
    /// Its firmware, in 16-bit words.
    pub program: Vec<u16>,
}

impl Opened {
    /// Reads a project; `firmware` answers the text of the HEX file it names.
    pub fn read(
        project: &str,
        firmware: impl FnOnce(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let project = Project::read(project).map_err(|e| e.to_string())?;
        let hex = firmware(&project.firmware)?;
        let program = parse_hex(&hex).map_err(|e| format!("{}: {e}", project.firmware))?;
        Ok(Self { project, program })
    }

    /// The same with the parts of every library it names, brought from GitHub
    /// when they are not on this computer yet.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn whole(self) -> Result<Self, String> {
        let project = lent::whole(self.project)?;
        Ok(Self { project, ..self })
    }

    /// Gets a project from the public repository it is kept in: `owner/name`,
    /// or the address of its page. It signs nothing: what is public is read
    /// by anyone.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_github(address: &str) -> Result<Self, String> {
        use protobench_publish::{Fetch, Repository, native};
        let at = Repository::parse(address).map_err(|e| e.to_string())?;
        let mut fetch = Fetch::new(at, None);
        let first = fetch.start();
        let fetched = native::run(first, |answer| fetch.answer(answer));
        let fetched = fetched.map_err(|e| e.to_string())?;
        Ok(Self {
            project: fetched.project,
            program: fetched.program,
        })
    }

    /// Reads a project from a file, with the program it names beside it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_file(path: &std::path::Path) -> Result<Self, String> {
        follow::read(path)
    }

    /// Reads the example of that name, as `parts` of `protobench mcp` lists it:
    /// `crossing`, `parking-sensor`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_example(name: &str) -> Result<Self, String> {
        let example = EXAMPLES.iter().find(|example| mcp::slug(example) == name);
        let example = example.ok_or_else(|| {
            let all: Vec<String> = EXAMPLES.iter().map(mcp::slug).collect();
            format!("no example called {name}: there is {}", all.join(", "))
        })?;
        Self::read(example.project, |_| Ok(example.hex.to_owned()))
    }

    /// The program of that name that comes with Protobench: one of an
    /// example, or the one a new project starts with.
    pub(crate) fn program_called(name: &str) -> Option<Vec<u16>> {
        let example = EXAMPLES.iter().find(|e| e.firmware == name);
        let hex = match example {
            Some(example) => example.hex,
            None if name == code::START => code::START_HEX,
            None => return None,
        };
        parse_hex(hex).ok()
    }

    /// What the program of that name that comes with Protobench was made
    /// from: the name of the file and its text.
    pub(crate) fn source_called(name: &str) -> Option<(String, String)> {
        let text = if name == code::START {
            code::start()
        } else {
            SOURCES.iter().find(|(firmware, _)| *firmware == name)?.1
        };
        Some((code::source_name(name), text.to_owned()))
    }

    /// The one that opens when none is named.
    pub fn example() -> Result<Self, String> {
        let [first, ..] = &EXAMPLES;
        let mut opened = Self::read(first.project, |_| Ok(first.hex.to_owned()))?;
        text::tr(first.name[0], first.name[1]).clone_into(&mut opened.project.name);
        Ok(opened)
    }

    #[cfg(test)]
    pub(crate) fn blink() -> Result<Self, String> {
        let [.., blink] = &EXAMPLES;
        Self::read(blink.project, |_| Ok(blink.hex.to_owned()))
    }

    /// Puts it on a bench.
    pub fn build(&self) -> Result<Built, String> {
        build(&self.project, &self.program).map_err(|e| e.to_string())
    }

    /// The same, for a window to show it even while the parts of a library
    /// are not here. Nothing goes on on it then.
    pub(crate) fn build_to_see(&self) -> Result<Built, String> {
        build_to_see(&self.project, &self.program).map_err(|e| e.to_string())
    }
}

/// Opens the window and blocks until it is closed. A project that came from
/// a `file` is followed: when the file is written again, by an assistant or
/// by hand, the window shows what it holds now.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(opened: Opened, file: Option<std::path::PathBuf>) -> eframe::Result {
    window(opened, |app| {
        if let Some(file) = file {
            app.follow(file);
        }
    })
}

/// The same for a run that was saved: it is done again, and the window shows
/// where it got to.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_saved(bundle: Bundle) -> eframe::Result {
    let opened = bundle.opened.clone();
    let name = opened.project.name.clone();
    window(opened, move |app| app.open_bundle(&name, bundle))
}

/// Opens the window with this on the bench, and does the rest as it opens.
#[cfg(not(target_arch = "wasm32"))]
fn window(opened: Opened, then: impl FnOnce(&mut App) + 'static) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Protobench")
            .with_app_id("com.3dneweraai.protobench")
            .with_inner_size(fits::SIZE)
            .with_min_inner_size([480.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Protobench",
        options,
        Box::new(move |cc| {
            let mut app = App::new(cc, opened)?;
            let (recorder, ready) = (app.trail.recorder.clone(), app.offers.ready.clone());
            faults::watch(recorder, ready, faults::file());
            then(&mut app);
            Ok(Box::new(app))
        }),
    )
}

/// Draws a project after it ran for `ms` milliseconds, and answers the pixels:
/// RGBA, from the top left.
#[cfg(not(target_arch = "wasm32"))]
pub fn shot(opened: Opened, ms: u64, size: (u32, u32), day: bool) -> Result<Vec<u8>, String> {
    let mut sim = sim::Sim::new(opened.whole()?)?;
    // What an eye would see at the end of it.
    sim.run_for(protobench_contracts::Span::from_ms(ms.saturating_sub(20)));
    sim.run_for(protobench_contracts::Span::from_ms(ms.min(20)));
    if let Some(error) = &sim.error {
        return Err(error.clone());
    }
    picture(&sim, size, day)
}

/// Draws a bench as it is, and answers the pixels: RGBA, from the top left.
#[cfg(not(target_arch = "wasm32"))]
fn picture(sim: &sim::Sim, size: (u32, u32), day: bool) -> Result<Vec<u8>, String> {
    use protobench_view::{Frame, Look, headless};
    #[allow(clippy::cast_precision_loss)]
    let aspect = size.0 as f32 / size.1.max(1) as f32;
    let camera = sim.scene.view(aspect).holding(&sim.scene.extent(), aspect);
    let frame = Frame {
        camera: &camera,
        look: if day { Look::Day } else { Look::Night },
        lamps: &sim.lamps,
        pressed: &sim.pressed,
        spins: &sim.spins(),
        screens: &sim.screens(),
        panels: &sim.panels(),
        pictures: &sim.pictures(),
        focus: &[],
        hidden: &[],
    };
    headless(&sim.scene, size, &frame)
}

#[cfg(target_arch = "wasm32")]
mod web {
    use eframe::wasm_bindgen::{self, JsCast, JsValue, prelude::*};

    use protobench_project::Project;
    use protobench_publish::Repository;

    use crate::{App, Opened};

    /// Starts Protobench in the canvas with id `canvas`.
    #[wasm_bindgen]
    #[allow(unreachable_pub)] // The page calls it, by way of the macro.
    pub async fn start(canvas: String) -> Result<(), JsValue> {
        console_error_panic_hook::set_once();
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(&canvas))
            .ok_or_else(|| JsValue::from_str("canvas not found"))?
            .dyn_into::<web_sys::HtmlCanvasElement>()?;
        let mut opened = Opened::example().map_err(|e| JsValue::from_str(&e))?;
        // What was on the bench last time, if it still opens.
        let kept = crate::store::load().and_then(|text| Project::read(&text).ok());
        // One that came from GitHub has a program of its own.
        let program = |project: &Project| {
            let own = crate::store::load_program(project);
            own.or_else(|| Opened::program_called(&project.firmware))
        };
        if let Some(project) = kept
            && let Some(program) = program(&project)
        {
            let kept = Opened { project, program };
            if kept.build_to_see().is_ok() {
                opened = kept;
            }
        }
        // A link names a project to open, `?open=owner/name`. It is asked of
        // GitHub once the window is there, and what was kept stays kept.
        let query = web_sys::window().and_then(|window| window.location().search().ok());
        let query = query.unwrap_or_default();
        let link = Repository::linked(&query);
        // Or one of ours, `?example=crossing`, as the public gallery opens it.
        let ours = crate::visit::example_in(&query).map(str::to_owned);
        // Or the address of one that an assistant built, `?from=https://…`,
        // which is asked for the same way.
        let sent = crate::sent::address(&query);
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    let mut app = App::new(cc, opened)?;
                    let recorder = app.trail.recorder.clone();
                    crate::faults::watch(recorder, app.offers.ready.clone());
                    if let Some(sent) = sent {
                        app.open_sent(sent);
                    } else if let Some(link) = link {
                        app.visit.copies = crate::visit::asks_for_a_copy(&query);
                        app.open_link(link);
                    } else if let Some(ours) = ours {
                        app.open_ours(&ours);
                    }
                    Ok(Box::new(app))
                }),
            )
            .await
    }

    /// Breaks, for `scripts/web-test.mjs` to see what the page says then. The
    /// page itself never calls it.
    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    pub fn break_for_a_test() {
        panic!("broken on purpose, for a test");
    }

    /// Where a button of the bars is, across and down, for
    /// `scripts/web-test.mjs` to press it: by the name it has in the source.
    /// Nothing when it does not show.
    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    pub fn place_of_a_button(name: &str) -> Vec<f32> {
        let place = crate::bars::place_of(name);
        place.map_or(Vec::new(), |at| vec![at.x, at.y])
    }
}

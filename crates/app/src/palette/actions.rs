//! Everything the window can be asked to do, in one list: each thing with
//! its name in both languages, other words for it, its sign, the key that
//! does the same, why it cannot be done now, and how it is done.
//!
//! One more is one more line of [`ACTIONS`].

use eframe::egui::{
    self, Color32, Key, Modifiers, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, vec2,
};
use protobench_view::Thing;

use super::Door;
use crate::{
    app::{App, NARROW},
    assistant, board, copies, files,
    github::Standing,
    inspect::{self, Step},
    panels::{self, SPEEDS},
    past,
    schematic::{self, Kept},
    scope,
    select::{self, stays_there},
    shopping, sides,
    text::{self, Language, tr},
    theme::{self, icon},
};

/// What an action is kept with when all of them show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Run,
    Bench,
    Selected,
    Panels,
    Project,
    Window,
}

impl Section {
    pub(super) const ALL: [Self; 6] = [
        Self::Run,
        Self::Bench,
        Self::Selected,
        Self::Panels,
        Self::Project,
        Self::Window,
    ];

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Run => tr("Running", "Execução"),
            Self::Bench => tr("The bench", "A bancada"),
            Self::Selected => tr("What is selected", "O que está selecionado"),
            Self::Panels => tr("Panels", "Painéis"),
            Self::Project => tr("The project", "O projeto"),
            Self::Window => tr("The window", "A janela"),
        }
    }
}

/// What stands before the name of an action.
#[derive(Debug, Clone, Copy)]
pub(super) enum Sign {
    Icon(char),
    /// Painted around a point, in the ink it is given.
    Drawn(fn(&Painter, Pos2, Color32)),
    Word(&'static str),
}

/// The keys that do the same as an action.
#[derive(Debug, Clone, Copy)]
pub(super) struct Shortcut {
    pub(super) modifiers: Modifiers,
    pub(super) key: Key,
}

impl Shortcut {
    pub(super) const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }

    /// What is written on each of the keys, in the order they go down.
    pub(super) fn caps(self, is_mac: bool) -> Vec<&'static str> {
        let mut caps = Vec::new();
        if self.modifiers.command {
            caps.push(if is_mac { "⌘" } else { "Ctrl" });
        }
        if self.modifiers.shift {
            caps.push(if is_mac { "⇧" } else { "Shift" });
        }
        caps.push(match self.key {
            Key::Space => tr("Space", "Espaço"),
            Key::Escape => "Esc",
            Key::Slash => "/",
            Key::ArrowLeft => "←",
            Key::ArrowRight => "→",
            Key::ArrowUp => "↑",
            Key::ArrowDown => "↓",
            other => other.name(),
        });
        caps
    }
}

/// Something the window can be asked to do.
#[derive(Debug)]
pub(super) struct Action {
    /// What it is remembered by, whatever it comes to be called.
    pub(super) id: &'static str,
    pub(super) section: Section,
    /// In English and in Portuguese.
    pub(super) names: [&'static str; 2],
    /// Other words for it, in both.
    pub(super) more: &'static str,
    pub(super) sign: Sign,
    pub(super) shortcut: Option<Shortcut>,
    /// Why it cannot be done now, when it cannot.
    pub(super) stop: fn(&App) -> Option<&'static str>,
    /// Whether it is on now, for what is on or off.
    pub(super) on: fn(&App) -> bool,
    pub(super) act: fn(&mut App, &egui::Context),
}

impl Action {
    /// One that can always be done, is never on, and has no key.
    const fn new(
        id: &'static str,
        section: Section,
        names: [&'static str; 2],
        more: &'static str,
        sign: Sign,
        act: fn(&mut App, &egui::Context),
    ) -> Self {
        Self {
            id,
            section,
            names,
            more,
            sign,
            shortcut: None,
            stop: |_| None,
            on: |_| false,
            act,
        }
    }

    /// The key that does the same. It is only told of here: the key itself is
    /// read where it always was.
    const fn key(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.shortcut = Some(Shortcut::new(modifiers, key));
        self
    }

    /// The same for a key that a browser has a use of its own for.
    const fn desk_key(self, modifiers: Modifiers, key: Key) -> Self {
        if cfg!(target_arch = "wasm32") {
            self
        } else {
            self.key(modifiers, key)
        }
    }

    const fn unless(mut self, stop: fn(&App) -> Option<&'static str>) -> Self {
        self.stop = stop;
        self
    }

    const fn on(mut self, on: fn(&App) -> bool) -> Self {
        self.on = on;
        self
    }

    /// What it is called in the language being spoken, and in the other.
    pub(super) fn called(&self) -> (&'static str, &'static str) {
        let [english, portuguese] = self.names;
        match text::language() {
            Language::English => (english, portuguese),
            Language::Portuguese => (portuguese, english),
        }
    }
}

/// The action of that id.
pub(super) fn action(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|action| action.id == id)
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const COMMAND: Modifiers = Modifiers::COMMAND;

pub(super) static ACTIONS: &[Action] = &[
    // Running.
    Action::new(
        "run",
        Section::Run,
        ["Run", "Rodar"],
        "start play go on resume simulate simulation iniciar comecar continuar simular simulacao \
         executar ligar",
        Sign::Icon(icon::PLAY),
        |app, _| app.press_run(),
    )
    .key(NONE, Key::Space)
    .unless(|app| is_running(app).then(|| tr("It is running already", "Já está rodando"))),
    Action::new(
        "pause",
        Section::Run,
        ["Pause", "Pausar"],
        "stop halt freeze parar congelar simulation simulacao",
        Sign::Icon(icon::PAUSE),
        |app, _| app.press_run(),
    )
    .key(NONE, Key::Space)
    .unless(|app| (!is_running(app)).then(|| tr("It is standing still already", "Já está parado"))),
    Action::new(
        "restart",
        Section::Run,
        ["Start over", "Recomeçar"],
        "restart reset reboot power reiniciar resetar zerar religar simulation simulacao",
        Sign::Icon(icon::RESTART),
        |app, _| app.sim.restart(),
    ),
    Action::new(
        "speed 1/100",
        Section::Run,
        ["Speed 1/100×", "Velocidade 1/100×"],
        SPEED,
        Sign::Word("1/100"),
        |app, _| app.sim.speed = SPEEDS[0].0,
    )
    .on(|app| goes_at(app, 0)),
    Action::new(
        "speed 1/10",
        Section::Run,
        ["Speed 1/10×", "Velocidade 1/10×"],
        SPEED,
        Sign::Word("1/10"),
        |app, _| app.sim.speed = SPEEDS[1].0,
    )
    .on(|app| goes_at(app, 1)),
    Action::new(
        "speed 1",
        Section::Run,
        ["Speed 1×, real time", "Velocidade 1×, tempo real"],
        "normal usual pace ritmo",
        Sign::Word("1×"),
        |app, _| app.sim.speed = SPEEDS[2].0,
    )
    .on(|app| goes_at(app, 2)),
    Action::new(
        "speed 2",
        Section::Run,
        ["Speed 2×", "Velocidade 2×"],
        SPEED_UP,
        Sign::Word("2×"),
        |app, _| app.sim.speed = SPEEDS[3].0,
    )
    .on(|app| goes_at(app, 3)),
    Action::new(
        "speed 4",
        Section::Run,
        ["Speed 4×", "Velocidade 4×"],
        SPEED_UP,
        Sign::Word("4×"),
        |app, _| app.sim.speed = SPEEDS[4].0,
    )
    .on(|app| goes_at(app, 4)),
    Action::new(
        "step over",
        Section::Run,
        ["Next line", "Próxima linha"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Over.draw(painter, at, ink)),
        |app, _| app.go(Step::Over),
    )
    .desk_key(NONE, Key::F10)
    .unless(no_step),
    Action::new(
        "step into",
        Section::Run,
        ["Into the function", "Entrar na função"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Into.draw(painter, at, ink)),
        |app, _| app.go(Step::Into),
    )
    .desk_key(NONE, Key::F11)
    .unless(no_step),
    Action::new(
        "step out",
        Section::Run,
        ["Out of the function", "Sair da função"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Out.draw(painter, at, ink)),
        |app, _| app.go(Step::Out),
    )
    .desk_key(SHIFT, Key::F11)
    .unless(|app| {
        let outside = || {
            tr(
                "It is not inside a function",
                "Não está dentro de uma função",
            )
        };
        no_step(app).or_else(|| (!app.sim.can_step_out()).then(outside))
    }),
    Action::new(
        "step instruction",
        Section::Run,
        ["One instruction", "Uma instrução"],
        STEP,
        Sign::Drawn(|painter, at, ink| Step::Instruction.draw(painter, at, ink)),
        |app, _| app.go(Step::Instruction),
    )
    .desk_key(NONE, Key::F9)
    .unless(no_step),
    // The bench.
    Action::new(
        "undo",
        Section::Bench,
        ["Undo", "Desfazer"],
        "back take voltar reverter ctrl z",
        Sign::Icon(icon::UNDO),
        |app, _| app.undo(),
    )
    .key(COMMAND, Key::Z)
    .unless(|app| {
        let none = || tr("There is nothing to undo", "Não tem nada pra desfazer");
        app.past.is_empty().then(none)
    }),
    Action::new(
        "redo",
        Section::Bench,
        ["Redo", "Refazer"],
        "again forward repetir ctrl y",
        Sign::Icon(icon::REDO),
        |app, _| app.redo(),
    )
    .key(COMMAND.plus(SHIFT), Key::Z)
    .unless(|app| {
        let none = || tr("There is nothing to redo", "Não tem nada pra refazer");
        app.future.is_empty().then(none)
    }),
    Action::new(
        "labels",
        Section::Bench,
        ["Labels", "Legendas"],
        "names tags pins nomes etiquetas rotulos pinos show hide mostrar esconder",
        Sign::Icon(icon::LABELS),
        |app, _| app.show(|shown| shown.labels ^= true),
    )
    .key(NONE, Key::L)
    .on(|app| app.shown.labels),
    Action::new(
        "current",
        Section::Bench,
        ["Current moving", "Energia passando"],
        "electricity flow corrente eletricidade fluxo show hide mostrar esconder",
        Sign::Icon(icon::CURRENT),
        |app, _| app.show(|shown| shown.current ^= true),
    )
    .key(NONE, Key::E)
    .on(|app| app.shown.current),
    Action::new(
        "sound",
        Section::Bench,
        ["Sound of the bench", "Som da bancada"],
        "mute unmute volume audio buzzer hear silenciar mudo ouvir ligar desligar",
        Sign::Drawn(|painter, at, ink| panels::speaker(painter, at, ink, false)),
        |app, _| app.muted = !app.muted,
    )
    .on(|app| !app.muted),
    Action::new(
        "breadboard",
        Section::Bench,
        ["Breadboard", "Protoboard"],
        "matriz contatos placa holes furos add remove por tirar",
        Sign::Drawn(board),
        |app, _| app.toggle_breadboard(),
    )
    .on(|app| app.sim.opened.project.breadboard)
    .unless(|app| {
        let project = &app.sim.opened.project;
        let full = || tr("There are things plugged in it", "Tem coisa encaixada nela");
        (project.breadboard && project.uses_breadboard()).then(full)
    }),
    Action::new(
        "see all",
        Section::Bench,
        ["See the whole bench", "Ver a bancada toda"],
        "zoom fit everything camera reset view home enquadrar tudo centralizar afastar visao",
        Sign::Drawn(|painter, at, ink| corners(painter, at, ink, 7.0)),
        |app, _| app.see_all(),
    )
    .unless(|app| {
        let is_there = || tr("All of it shows already", "Ela já aparece toda");
        app.is_seeing_all().then(is_there)
    }),
    // What is selected.
    Action::new(
        "see selected",
        Section::Selected,
        ["See it up close", "Ver de perto"],
        "zoom focus frame closer selected selection part aproximar enquadrar selecionado \
         componente",
        Sign::Drawn(|painter, at, ink| {
            corners(painter, at, ink, 7.0);
            painter.circle_filled(at, 2.6, ink);
        }),
        |app, _| {
            if let Some(thing) = app.asked {
                app.see_up_close(thing);
            }
        },
    )
    .unless(|app| {
        let place = app.asked.and_then(|thing| app.sim.scene.body(thing));
        place.is_none().then(select_a_part)
    }),
    Action::new(
        "rename",
        Section::Selected,
        ["Rename the part", "Renomear o componente"],
        "name call label nome nomear apelido selected selecionado",
        Sign::Drawn(select::pencil),
        |app, _| {
            clear_the_bench(app);
            if let [part] = app.selection()[..] {
                app.start_naming(part);
            }
        },
    )
    .key(NONE, Key::F2)
    .unless(|app| one_part(app).err()),
    Action::new(
        "turn",
        Section::Selected,
        ["Turn the part", "Girar o componente"],
        "rotate spin rotacionar virar rodar selected selecionado",
        Sign::Icon(icon::TURN),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.turn(part);
            }
        },
    )
    .key(NONE, Key::R)
    .unless(no_turn),
    Action::new(
        "flip",
        Section::Selected,
        [
            "Flip the part end for end",
            "Virar o componente ao contrário",
        ],
        "reverse invert swap legs polarity inverter trocar pernas polaridade selected selecionado",
        Sign::Drawn(sides::two_arrows),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.flip(part);
            }
        },
    )
    .key(NONE, Key::V)
    .unless(no_turn),
    Action::new(
        "best side",
        Section::Selected,
        ["Best side of the part", "Melhor lado do componente"],
        "auto automatic face turn automatico frente virar girar selected selecionado",
        Sign::Word("Auto"),
        |app, _| {
            if let [part] = app.selection()[..] {
                app.best_side(part);
            }
        },
    )
    .unless(no_turn),
    Action::new(
        "lock",
        Section::Selected,
        ["Lock in place", "Travar no lugar"],
        "unlock padlock fix destravar cadeado prender fixar selected selecionado",
        Sign::Drawn(|painter, at, ink| theme::padlock(painter, at, ink, 14.0, true)),
        |app, _| app.toggle_lock(),
    )
    .key(SHIFT, Key::L)
    .on(|app| {
        let parts = app.selection();
        !parts.is_empty() && parts.iter().all(|part| app.is_locked(*part))
    })
    .unless(|app| app.selection().is_empty().then(select_a_part)),
    Action::new(
        "remove",
        Section::Selected,
        ["Remove what is selected", "Apagar o que está selecionado"],
        "delete erase trash part wire excluir deletar remover tirar componente fio",
        Sign::Icon(icon::TRASH),
        |app, _| app.remove(),
    )
    .key(NONE, Key::Delete)
    .unless(|app| {
        let parts = app.selection();
        if matches!(app.asked, Some(Thing::Wire(_))) {
            None
        } else if parts.is_empty() {
            Some(tr(
                "Select a part or a wire first",
                "Selecione um componente ou um fio antes",
            ))
        } else {
            let locked = parts.iter().all(|part| app.is_locked(*part));
            locked.then(|| App::kept_there(parts.len()))
        }
    }),
    Action::new(
        "duplicate",
        Section::Selected,
        ["Duplicate", "Duplicar"],
        "copy again another clone twin copiar repetir outro igual clonar selected selecionado",
        Sign::Drawn(copies::one_more),
        |app, _| {
            clear_the_bench(app);
            app.duplicate_parts();
        },
    )
    .key(COMMAND, Key::D)
    .unless(|app| app.selection().is_empty().then(select_a_part)),
    Action::new(
        "copy",
        Section::Selected,
        ["Copy", "Copiar"],
        "clipboard area transferencia selected selecionado",
        Sign::Drawn(copies::sheets),
        App::copy_parts,
    )
    .key(COMMAND, Key::C)
    .unless(|app| app.selection().is_empty().then(select_a_part)),
    Action::new(
        "cut",
        Section::Selected,
        ["Cut", "Recortar"],
        "clipboard scissors area transferencia tesoura selected selecionado",
        Sign::Drawn(copies::scissors),
        App::cut_parts,
    )
    .key(COMMAND, Key::X)
    .unless(no_move),
    Action::new(
        "paste",
        Section::Bench,
        ["Paste", "Colar"],
        "clipboard put copy area transferencia copia componentes",
        Sign::Drawn(copies::clipboard),
        |app, _| {
            clear_the_bench(app);
            app.paste_parts();
        },
    )
    .key(COMMAND, Key::V)
    .unless(|app| {
        let none = || tr("Nothing was copied yet", "Nada foi copiado ainda");
        app.copied.is_none().then(none)
    }),
    Action::new(
        "move left",
        Section::Selected,
        ["Move one hole left", "Mover um furo para a esquerda"],
        "nudge push move hole furo empurrar mover selected selecionado",
        Sign::Word("←"),
        |app, _| app.nudge_once(Key::ArrowLeft),
    )
    .key(NONE, Key::ArrowLeft)
    .unless(no_move),
    Action::new(
        "move right",
        Section::Selected,
        ["Move one hole right", "Mover um furo para a direita"],
        "nudge push move hole furo empurrar mover selected selecionado",
        Sign::Word("→"),
        |app, _| app.nudge_once(Key::ArrowRight),
    )
    .key(NONE, Key::ArrowRight)
    .unless(no_move),
    Action::new(
        "move back",
        Section::Selected,
        ["Move one hole away", "Mover um furo para longe"],
        "up back farther cima tras nudge push move hole furo empurrar mover selected selecionado",
        Sign::Word("↑"),
        |app, _| app.nudge_once(Key::ArrowUp),
    )
    .key(NONE, Key::ArrowUp)
    .unless(no_move),
    Action::new(
        "move front",
        Section::Selected,
        ["Move one hole closer", "Mover um furo para perto"],
        "down front nearer baixo frente nudge push move hole furo empurrar mover selected selecionado",
        Sign::Word("↓"),
        |app, _| app.nudge_once(Key::ArrowDown),
    )
    .key(NONE, Key::ArrowDown)
    .unless(no_move),
    Action::new(
        "select nothing",
        Section::Selected,
        ["Select nothing", "Não selecionar nada"],
        "deselect clear unselect desmarcar limpar selecao",
        Sign::Icon(icon::CLOSE),
        |app, _| app.asked = None,
    )
    .key(NONE, Key::Escape)
    .unless(|app| {
        let none = || tr("Nothing is selected", "Não tem nada selecionado");
        app.asked.is_none().then(none)
    }),
    // Panels.
    Action::new(
        "list",
        Section::Panels,
        ["List of parts", "Lista de componentes"],
        "catalog library sidebar panel catalogo biblioteca pecas painel lateral",
        Sign::Icon(icon::SIDEBAR),
        |app, _| {
            let shows = is_listed(app);
            put_away_beside(app);
            app.listed = !shows;
            if app.listed && is_narrow(app) {
                app.clear_column();
                app.asked = None;
            }
        },
    )
    .on(is_listed),
    Action::new(
        "search the parts",
        Section::Panels,
        ["Search the parts", "Buscar componentes"],
        "find add component procurar achar pecas adicionar colocar",
        Sign::Icon(icon::SEARCH),
        |app, _| {
            put_away_beside(app);
            app.seek_parts();
        },
    )
    .key(NONE, Key::Slash),
    Action::new(
        "inspector",
        Section::Panels,
        ["Inspector", "Inspetor"],
        "details properties settings measurements panel detalhes propriedades ajustes medidas \
         painel",
        Sign::Icon(icon::INSPECTOR),
        |app, _| app.toggle_inspector(),
    )
    .on(|app| app.inspecting && !is_narrow(app))
    .unless(|app| {
        let by_itself = || {
            tr(
                "In a narrow window it comes with what is selected",
                "Numa janela estreita ele vem com o que está selecionado",
            )
        };
        is_narrow(app).then(by_itself)
    }),
    Action::new(
        "scope",
        Section::Panels,
        ["Oscilloscope", "Osciloscópio"],
        "scope signal wave voltage logic analyzer sinal onda tensao analisador logico i2c spi uart",
        Sign::Drawn(scope::wave),
        |app, _| {
            if comes_forward(app, |app| app.scope.open) {
                app.toggle_scope();
            }
        },
    )
    .key(NONE, Key::O)
    .on(|app| app.scope.open && !is_behind(app)),
    Action::new(
        "monitor",
        Section::Panels,
        ["Serial monitor", "Monitor serial"],
        "console terminal print uart usb text texto println",
        Sign::Icon(icon::SERIAL),
        |app, _| {
            let shows = app.talk.open && !app.talk.plots;
            app.talk.plots = false;
            if comes_forward(app, |app| app.talk.open) && (shows || !app.talk.open) {
                app.press_monitor(is_narrow(app));
            }
        },
    )
    .on(|app| app.talk.open && !app.talk.plots && !is_behind(app)),
    Action::new(
        "plotter",
        Section::Panels,
        ["Serial plotter", "Plotter serial"],
        "graph chart numbers plot grafico numeros curva desenhar",
        Sign::Drawn(curve),
        |app, _| {
            let shows = app.talk.open && app.talk.plots;
            app.talk.plots = true;
            if comes_forward(app, |app| app.talk.open) && (shows || !app.talk.open) {
                app.press_monitor(is_narrow(app));
            }
        },
    )
    .on(|app| app.talk.open && app.talk.plots && !is_behind(app)),
    Action::new(
        "inside",
        Section::Panels,
        ["Inside the chip", "Dentro do chip"],
        "debugger debug registers memory variables timers ports depurador depurar registradores \
         memoria variaveis portas atmega328p",
        Sign::Drawn(inspect::drawn_chip),
        |app, _| {
            if comes_forward(app, |app| app.inside.open) {
                app.look_inside();
            }
        },
    )
    .key(NONE, Key::I)
    .on(|app| app.inside.open && !is_behind(app)),
    Action::new(
        "problems",
        Section::Panels,
        ["Problems of the circuit", "Problemas do circuito"],
        "wrong error mistake check warning burn fix erro errado defeito verificar aviso queimar \
         consertar",
        Sign::Icon(icon::WARNING),
        |app, _| {
            if comes_forward(app, App::shows_problems) {
                app.toggle_problems();
            }
        },
    )
    .key(NONE, Key::P)
    .on(|app| app.shows_problems() && !is_behind(app)),
    Action::new(
        "shopping",
        Section::Panels,
        ["Shopping list", "Lista de compras"],
        "buy purchase cart store materials bom wiring comprar carrinho loja onde materiais \
         montagem",
        Sign::Drawn(shopping::cart),
        |app, _| {
            if comes_forward(app, App::shows_shopping) {
                app.toggle_shopping();
            }
        },
    )
    .key(NONE, Key::B)
    .on(|app| app.shows_shopping() && !is_behind(app)),
    Action::new(
        "board",
        Section::Panels,
        ["Real board", "Placa de verdade"],
        "arduino uno usb upload flash send port enviar gravar porta clone ch340",
        Sign::Drawn(board::trident),
        |app, _| {
            if comes_forward(app, App::shows_board) {
                app.toggle_board();
            }
        },
    )
    .key(NONE, Key::U)
    .on(|app| app.shows_board() && !is_behind(app)),
    Action::new(
        "files",
        Section::Panels,
        ["Code and files", "Código e arquivos"],
        "editor program sketch source json readme programa fonte escrever write \
         breakpoint",
        Sign::Drawn(files::written_sheet),
        |app, _| app.toggle_files(),
    )
    .key(NONE, Key::F)
    .on(|app| app.files.open),
    Action::new(
        "schematic",
        Section::Panels,
        ["Schematic", "Esquemático"],
        "diagram circuit symbols electrical drawing esquema diagrama circuito simbolos eletrico \
         desenho",
        Sign::Drawn(schematic::ground),
        |app, _| app.toggle_schematic(),
    )
    .key(NONE, Key::S)
    .on(|app| app.diagram.open),
    Action::new(
        "measures",
        Section::Panels,
        ["Measure on the schematic", "Medir no esquemático"],
        "volts amperes voltage multimeter numbers tensao multimetro numeros medidas",
        Sign::Drawn(schematic::meter),
        |app, _| {
            let shows = app.diagram.open && app.diagram.measures;
            app.diagram.measures = !shows;
            if !app.diagram.open {
                app.toggle_schematic();
            }
        },
    )
    .on(|app| app.diagram.open && app.diagram.measures),
    Action::new(
        "schematic svg",
        Section::Panels,
        ["Save the schematic as SVG", "Salvar o esquemático como SVG"],
        "export download file vector drawing exportar baixar arquivo vetor desenho",
        Sign::Drawn(schematic::tray),
        |app, _| app.save_schematic(Kept::Svg),
    ),
    Action::new(
        "schematic png",
        Section::Panels,
        ["Save the schematic as PNG", "Salvar o esquemático como PNG"],
        "export download file picture image drawing exportar baixar arquivo imagem figura desenho",
        Sign::Drawn(schematic::tray),
        |app, _| app.save_schematic(Kept::Png),
    ),
    #[cfg(not(target_arch = "wasm32"))]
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
    .key(COMMAND, Key::Enter)
    .unless(|app| {
        let is_at_it = || tr("It is being built", "Já está compilando");
        (app.code.built == crate::code::Built::Building).then(is_at_it)
    }),
    #[cfg(target_arch = "wasm32")]
    Action::new(
        "load",
        Section::Panels,
        ["Load a .hex", "Carregar um .hex"],
        "program firmware file open programa arquivo abrir gravar",
        Sign::Word(".hex"),
        |app, ctx| app.pick(ctx),
    ),
    // The project.
    Action::new(
        "new",
        Section::Project,
        ["New project", "Projeto novo"],
        "empty blank create criar vazio bancada limpar",
        Sign::Icon(icon::NEW),
        |app, _| app.start_empty(),
    ),
    Action::new(
        "examples",
        Section::Project,
        ["Examples", "Exemplos"],
        "samples demo learn projects aprender prontos projetos",
        Sign::Icon(icon::EXAMPLE),
        |app, _| app.palette.open_door(Door::Examples),
    ),
    Action::new(
        "projects",
        Section::Project,
        ["Browse projects", "Ver projetos"],
        "open my mine community gallery github load abrir meus comunidade galeria carregar",
        Sign::Drawn(tiles),
        |app, _| app.browse_projects(),
    ),
    Action::new(
        "history",
        Section::Project,
        ["History", "Histórico"],
        "versions version before go back restore undo saves older versao versoes antes voltar \
         restaurar anterior antigo",
        Sign::Drawn(past::clock),
        |app, _| app.browse_versions(),
    )
    .key(NONE, Key::H),
    Action::new(
        "github",
        Section::Project,
        ["Share and publish", "Compartilhar e publicar"],
        "github save account repository license salvar guardar conta repositorio licenca nome \
         rename project",
        Sign::Icon(icon::SHARE),
        |app, _| app.palette.open_door(Door::Github),
    ),
    Action::new(
        "link",
        Section::Project,
        ["Copy the link", "Copiar o link"],
        "url address share send endereco compartilhar enviar mandar",
        Sign::Drawn(chain),
        |app, ctx| {
            if let Standing::Kept(at) | Standing::Theirs(at) = standing(app) {
                app.copy_link(ctx, &at);
            }
        },
    )
    .unless(|app| match standing(app) {
        Standing::Kept(_) | Standing::Theirs(_) => None,
        _ => Some(tr(
            "What is on the bench is not on GitHub yet",
            "O que está na bancada ainda não está no GitHub",
        )),
    }),
    Action::new(
        "assistant",
        Section::Project,
        ["Build with AI", "Criar com IA"],
        "assistant claude mcp agent assistente agente inteligencia artificial",
        Sign::Drawn(assistant::stars),
        |app, _| app.palette.open_door(Door::Assistant),
    )
    .unless(|app| {
        let elsewhere = || {
            tr(
                "It is set up in a wider window, on a computer",
                "Isso se faz numa janela mais larga, num computador",
            )
        };
        is_narrow(app).then(elsewhere)
    }),
    // The window.
    Action::new(
        "report",
        Section::Window,
        ["Report a problem", "Relatar um problema"],
        "bug issue crash feedback erro falha defeito suporte",
        Sign::Icon(icon::INFO),
        |app, _| app.ask_to_tell(),
    )
    .desk_key(NONE, Key::F1),
    Action::new(
        "english",
        Section::Window,
        ["Speak English", "Falar inglês (English)"],
        LANGUAGE,
        Sign::Word("EN"),
        |_, _| text::speak(Language::English),
    )
    .on(|_| text::language() == Language::English),
    Action::new(
        "portuguese",
        Section::Window,
        ["Speak Portuguese (Português)", "Falar português"],
        LANGUAGE,
        Sign::Word("PT"),
        |_, _| text::speak(Language::Portuguese),
    )
    .on(|_| text::language() == Language::Portuguese),
];

const SPEED: &str = "slow motion slower time pace devagar lento camera lenta ritmo";
const SPEED_UP: &str = "fast faster time pace rapido acelerar ritmo";
/// The steps come after the debugger itself for whoever types its name: it is
/// not a word of theirs, but the start of one.
const STEP: &str = "step passo code codigo debugger-step depurador-passo";
const LANGUAGE: &str = "language idioma lingua translate traduzir";

fn is_narrow(app: &App) -> bool {
    app.whole_rect.width() < NARROW
}

fn is_running(app: &App) -> bool {
    app.sim.running && app.sim.error.is_none()
}

/// Whether time goes at that one of the speeds.
fn goes_at(app: &App, n: usize) -> bool {
    let speed = SPEEDS.get(n).map(|(speed, _)| *speed);
    speed.is_some_and(|speed| (speed - app.sim.speed).abs() < 1e-9)
}

/// Whether the list of parts is there to be seen: the files and the schematic
/// take its place.
fn is_listed(app: &App) -> bool {
    app.listed && !app.has_beside()
}

/// Puts away what is in the place of the list of parts.
fn put_away_beside(app: &mut App) {
    if app.files.open {
        app.toggle_files();
    }
    if app.diagram.open {
        app.toggle_schematic();
    }
}

/// Whether the files cover the bench, and what comes from below with it.
fn is_behind(app: &App) -> bool {
    is_narrow(app) && app.files.open
}

/// Puts away the files where they cover the bench.
pub(super) fn clear_the_bench(app: &mut App) {
    if is_behind(app) {
        app.toggle_files();
    }
}

/// Puts away what covers a panel. Whether it is still to be opened or put
/// away: one that was open under the files only comes into sight.
fn comes_forward(app: &mut App, is_open: fn(&App) -> bool) -> bool {
    let was_behind = is_behind(app) && is_open(app);
    clear_the_bench(app);
    !was_behind
}

fn standing(app: &App) -> Standing {
    app.github.standing(&app.sim.opened.project)
}

fn select_a_part() -> &'static str {
    tr("Select a part first", "Selecione um componente antes")
}

/// The only part that is selected, or why there is none.
fn one_part(app: &App) -> Result<usize, &'static str> {
    match app.selection()[..] {
        [part] => Ok(part),
        [] => Err(select_a_part()),
        _ => Err(tr(
            "One part at a time: select only one",
            "Um componente por vez: selecione só um",
        )),
    }
}

/// Why what is selected cannot be turned.
fn no_turn(app: &App) -> Option<&'static str> {
    let part = match one_part(app) {
        Ok(part) => part,
        Err(why) => return Some(why),
    };
    if app.is_locked(part) {
        return Some(stays_there());
    }
    let parts = &app.sim.opened.project.parts;
    parts.get(part).and_then(sides::fixed)
}

/// Why no part of what is selected can leave its place.
fn no_move(app: &App) -> Option<&'static str> {
    let parts = app.selection();
    if parts.is_empty() {
        return Some(select_a_part());
    }
    let locked = parts.iter().all(|part| app.is_locked(*part));
    locked.then(|| App::kept_there(parts.len()))
}

/// Why the program cannot go one step on.
fn no_step(app: &App) -> Option<&'static str> {
    if app.sim.error.is_some() {
        let text = tr(
            "The program stopped at an error: start over",
            "O programa parou num erro: recomece",
        );
        Some(text)
    } else if app.sim.running {
        Some(tr("Pause it first", "Pause antes"))
    } else {
        None
    }
}

/// A breadboard from above.
fn board(painter: &Painter, middle: Pos2, ink: Color32) {
    let body = Rect::from_center_size(middle, vec2(17.0, 12.0));
    let stroke = Stroke::new(1.4, ink);
    painter.rect_stroke(body, 2.0, stroke, StrokeKind::Middle);
    for x in [-5.0, -1.7, 1.7, 5.0] {
        for y in [-3.0, 3.0] {
            painter.circle_filled(middle + vec2(x, y), 0.9, ink);
        }
    }
    let ditch = [middle - vec2(5.5, 0.0), middle + vec2(5.5, 0.0)];
    painter.line_segment(ditch, Stroke::new(1.0, ink));
}

/// The four corners of a frame, that far from the middle.
fn corners(painter: &Painter, middle: Pos2, ink: Color32, far: f32) {
    let stroke = Stroke::new(1.5, ink);
    let long = far * 0.55;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = middle + vec2(x, y) * far;
        let line = vec![
            corner - vec2(x * long, 0.0),
            corner,
            corner - vec2(0.0, y * long),
        ];
        painter.add(Shape::line(line, stroke));
    }
}

/// Numbers drawn as a line, over the two lines they are measured from.
fn curve(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let at = |(x, y): (f32, f32)| middle + vec2(x, y);
    let sides = [(-7.5, -7.0), (-7.5, 7.0), (7.5, 7.0)].map(at);
    painter.add(Shape::line(sides.to_vec(), stroke));
    let line = [(-4.5, 3.0), (-1.5, -2.0), (1.5, 1.0), (6.5, -5.5)].map(at);
    painter.add(Shape::line(line.to_vec(), stroke));
}

/// Cards side by side.
pub(super) fn tiles(painter: &Painter, middle: Pos2, ink: Color32) {
    for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
        let tile = Rect::from_center_size(middle + vec2(x, y), vec2(5.6, 5.6));
        painter.rect_stroke(tile, 1.4, Stroke::new(1.4, ink), StrokeKind::Middle);
    }
}

/// Two links of a chain.
fn chain(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    for x in [-3.8, 3.8] {
        let link = Rect::from_center_size(middle + vec2(x, 0.0), vec2(9.0, 6.4));
        painter.rect_stroke(link, 3.2, stroke, StrokeKind::Middle);
    }
}

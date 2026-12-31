//! Building with an assistant: what to tell one so that it has the bench, in
//! words to copy. The assistant itself is served by `protobench mcp`.

use eframe::egui::{self, Color32, Pos2, RichText, Sense, Shape, Stroke, Ui, vec2};

use crate::{
    app::App,
    bars::{Bar, Menu, OnBar},
    feature::{Action, Feature, Section, Sign},
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature =
    Feature::new("assistant")
        .actions(ACTIONS)
        .bar(&[OnBar::new("assistant", Bar::Project, 90)
            // A phone has no assistant to give the bench to.
            .when_wide()
            .signed(|app| {
                if is_with_one(app) {
                    Sign::Drawn(star_with_a_light)
                } else {
                    Sign::Drawn(stars)
                }
            })
            .menu(Menu::new(12, |app, ui, _, _| app.assistant(ui)).stays())]);

const ACTIONS: &[Action] = &[Action::new(
    "assistant",
    Section::Project,
    ["Build with AI", "Criar com IA"],
    "assistant claude mcp agent assistente agente inteligencia artificial",
    Sign::Drawn(stars),
    |app, _| app.open_menu("assistant"),
)
.unless(|app| {
    let elsewhere = || {
        tr(
            "It is set up in a wider window, on a computer",
            "Isso se faz numa janela mais larga, num computador",
        )
    };
    app.is_narrow().then(elsewhere)
})
.at(70)];

/// Where it is told how to put Protobench on a computer.
const INSTALL: &str = "https://github.com/3dneweraai/protobench#build-with-ai";

/// A star of four points, as a sign of what an assistant makes.
fn star(painter: &egui::Painter, middle: Pos2, long: f32, ink: Color32) {
    let wide = long * 0.3;
    for (x, y) in [(wide, long), (long, wide)] {
        let points = vec![
            middle - vec2(0.0, y),
            middle + vec2(x, 0.0),
            middle + vec2(0.0, y),
            middle - vec2(x, 0.0),
        ];
        painter.add(Shape::convex_polygon(points, ink, Stroke::NONE));
    }
}

/// The sign of the assistants: a star, and a small one beside it.
pub(crate) fn stars(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    star(painter, middle + vec2(-1.5, 1.5), 6.5, ink);
    star(painter, middle + vec2(5.0, -5.0), 3.0, ink);
}

/// The same while there is one connected: with a light on it.
fn star_with_a_light(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    star(painter, middle + vec2(-1.5, 1.5), 6.5, ink);
    let is_dark = painter.ctx().global_style().visuals.dark_mode;
    let light = theme::tokens(is_dark).ok;
    painter.circle_filled(middle + vec2(6.5, -6.5), 3.5, light);
}

#[cfg(not(target_arch = "wasm32"))]
fn is_with_one(app: &App) -> bool {
    app.has_company()
}

/// A page has none.
#[cfg(target_arch = "wasm32")]
fn is_with_one(_: &App) -> bool {
    false
}

/// The program an assistant starts to have the bench: this one, where it is
/// on this computer.
#[cfg(not(target_arch = "wasm32"))]
fn program() -> String {
    let own = std::env::current_exe().ok();
    own.map_or_else(
        || "protobench".to_owned(),
        |own| own.to_string_lossy().into_owned(),
    )
}

/// A page starts nothing: it is the one a computer has.
#[cfg(target_arch = "wasm32")]
fn program() -> String {
    "protobench".to_owned()
}

/// What is typed in a terminal to give the bench to Claude Code.
pub(crate) fn command(program: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/\\:._-".contains(c);
    if program.chars().all(plain) {
        format!("claude mcp add protobench -- {program} mcp")
    } else {
        format!("claude mcp add protobench -- \"{program}\" mcp")
    }
}

/// And what goes in the settings of any other assistant that speaks MCP.
pub(crate) fn settings(program: &str) -> String {
    let settings = serde_json::json!({
        "mcpServers": {"protobench": {"command": program, "args": ["mcp"]}}
    });
    settings.to_string()
}

impl App {
    /// Words in a box, with a button that copies them.
    fn copied(&mut self, ui: &mut Ui, text: &str, name: &str) {
        let t = theme::of(ui);
        let font = egui::FontId::monospace(11.0);
        let wide = ui.available_width();
        let words = ui
            .painter()
            .layout(text.to_owned(), font, t.ink, wide - 20.0);
        let size = vec2(wide, words.size().y + 16.0);
        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(place, 8.0, t.inset);
        ui.painter()
            .galley(place.min + vec2(10.0, 8.0), words, t.ink);
        let response = theme::button(ui, icon::NEXT, name, t.ink);
        if response.clicked() {
            ui.ctx().copy_text(text.to_owned());
            self.tell(tr("Copied.", "Copiado."));
        }
    }

    /// How an assistant is given the bench, and what to ask of it.
    pub(crate) fn assistant(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.set_width(320.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let dim = |text: &str| RichText::new(text).color(t.ink_dim);

        ui.label(theme::section(t, tr("BUILD WITH AI", "CRIAR COM IA")));
        ui.label(dim(tr(
            "An assistant such as Claude builds the circuit, writes its program and tries it, \
             and this window shows each one as it is built.",
            "Um assistente como o Claude monta o circuito, escreve o programa e testa, e esta \
             janela mostra cada um conforme ele monta.",
        )));
        if cfg!(target_arch = "wasm32") {
            ui.label(dim(tr(
                "It works with Protobench on a computer, not with this page.",
                "Funciona com o Protobench instalado no computador, não com esta página.",
            )));
            let how = tr("How to install it", "Como instalar");
            if ui.link(how).on_hover_text(INSTALL).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(INSTALL));
            }
        }

        theme::rule(ui);
        ui.label(theme::section(
            t,
            tr("1 · CONNECT IT, ONCE", "1 · CONECTE, UMA VEZ"),
        ));
        let program = program();
        ui.label(dim(tr(
            "In Claude Code, in a terminal:",
            "No Claude Code, num terminal:",
        )));
        let copy = tr("Copy the command", "Copiar o comando");
        self.copied(ui, &command(&program), copy);
        ui.label(dim(tr(
            "In any other assistant that speaks MCP, in its settings:",
            "Em qualquer outro assistente que fale MCP, nas configurações dele:",
        )));
        let copy = tr("Copy the settings", "Copiar a configuração");
        self.copied(ui, &settings(&program), copy);

        theme::rule(ui);
        ui.label(theme::section(
            t,
            tr("2 · ASK FOR IT", "2 · PEÇA O QUE QUER"),
        ));
        let ask = tr(
            "Build a traffic light with a button for people to cross on Protobench, try it and \
             show it to me.",
            "Monte no Protobench um semáforo com botão para pedestre, teste e me mostre.",
        );
        let copy = tr("Copy the request", "Copiar o pedido");
        self.copied(ui, ask, copy);
        let stays = tr(
            "What it builds is a file of yours. Opened here, it goes to your GitHub like any \
             other project, with its program and what that was made from.",
            "O que ele monta é um arquivo seu. Aberto aqui, vai pro seu GitHub como qualquer \
             outro projeto, com o programa e o código dele.",
        );
        ui.label(
            RichText::new(stays)
                .font(theme::regular(11.0))
                .color(t.ink_faint),
        );
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::app::tests::{picture, window};

    #[test]
    fn the_assistant_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("claude", "assistant")]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_window_tells_how_to_build_with_an_assistant() {
        let mut harness = window(vec2(1360.0, 860.0), egui::Theme::Dark);
        harness.run_steps(4);
        harness
            .get_by_label(tr("Build with AI", "Criar com IA"))
            .click();
        harness.run_steps(3);
        picture(&mut harness, "assistant.png");
        let copy = tr("Copy the command", "Copiar o comando");
        // It is all inside the window.
        let last = harness
            .get_by_label(tr("Copy the request", "Copiar o pedido"))
            .rect();
        assert!(last.bottom() < 860.0, "{last:?}");
        harness.get_by_label(copy).click();
        harness.run_steps(2);
        let said = harness.state().said.clone().unwrap().0;
        assert_eq!(said, tr("Copied.", "Copiado."));

        // A phone has no room for it, and nothing to give the bench to.
        let mut harness = window(vec2(390.0, 760.0), egui::Theme::Dark);
        harness.run_steps(4);
        let name = tr("Build with AI", "Criar com IA");
        assert!(harness.query_by_label(name).is_none());
    }

    #[test]
    fn what_is_copied_starts_this_program() {
        assert_eq!(
            command("/usr/bin/protobench"),
            "claude mcp add protobench -- /usr/bin/protobench mcp"
        );
        // A folder with a space in its name, or the backslashes of Windows.
        assert_eq!(
            command("/home/ada lovelace/protobench"),
            "claude mcp add protobench -- \"/home/ada lovelace/protobench\" mcp"
        );
        let settings: serde_json::Value =
            serde_json::from_str(&settings("C:\\Program Files\\protobench.exe")).unwrap();
        let server = &settings["mcpServers"]["protobench"];
        assert_eq!(server["command"], "C:\\Program Files\\protobench.exe");
        assert_eq!(server["args"][0], "mcp");
    }
}

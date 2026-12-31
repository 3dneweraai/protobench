//! A scenario, typed in: a text that is kept in its file as it is typed, and
//! read again when another hand writes it.
//!
//! What is typed over a file that changed meanwhile is not written over it by
//! itself: whoever is typing says which of the two stays.

use std::path::PathBuf;

use eframe::egui::{self, Sense, Ui, vec2};
use protobench_scenario::read;

use super::{Entry, Files, Language, Mark, Text, draft::QUIET, text_view};
use crate::{
    app::App,
    text::tr,
    theme::{self, icon},
};

/// The scenario that is typed in, and how it stands with its file.
#[derive(Debug, Default)]
pub(super) struct Writing {
    /// Where its file is. With none it is only read.
    path: Option<PathBuf>,
    text: String,
    /// What the file had when the text was last the same.
    agreed: String,
    /// Since when it has something typed that the file has not, in seconds of
    /// the window.
    typed: Option<f64>,
    /// What the file has, when another hand wrote it meanwhile.
    other: Option<String>,
    /// Why the file was not written.
    trouble: Option<String>,
}

impl Writing {
    /// Takes in what a file has now. Another file takes the place of this one.
    fn follow(&mut self, path: PathBuf, there: &str) {
        if self.path.as_ref() != Some(&path) {
            *self = Self {
                path: Some(path),
                text: there.to_owned(),
                agreed: there.to_owned(),
                ..Self::default()
            };
        } else if there == self.text {
            self.agree();
        } else if there == self.agreed {
            self.other = None;
        } else if self.typed.is_some() {
            self.other = Some(there.to_owned());
        } else {
            there.clone_into(&mut self.text);
            self.agree();
        }
    }

    /// The file has what the text has.
    fn agree(&mut self) {
        self.agreed.clone_from(&self.text);
        (self.typed, self.other, self.trouble) = (None, None, None);
    }

    /// Whether what was typed is to be written now.
    fn is_due(&self, now: f64) -> bool {
        self.other.is_none() && self.typed.is_some_and(|since| now - since >= QUIET)
    }

    /// Writes what was typed. What the file has is looked at right before:
    /// what another hand wrote is not lost.
    #[cfg(not(target_arch = "wasm32"))]
    fn keep(&mut self, now: f64) {
        let Some(path) = self.path.clone().filter(|_| self.typed.is_some()) else {
            return;
        };
        if let Ok(there) = std::fs::read_to_string(&path) {
            self.follow(path.clone(), &there);
        }
        if self.typed.is_none() || self.other.is_some() {
            return;
        }
        match crate::follow::stage(&path, &self.text).and_then(crate::follow::Staged::put) {
            Ok(()) => self.agree(),
            Err(why) => {
                self.trouble = Some(why);
                // It is tried again, in a while.
                self.typed = Some(now + 2.0);
            }
        }
    }

    // A page writes no file, and nothing is typed there.
    #[cfg(target_arch = "wasm32")]
    fn keep(&mut self, _: f64) {
        self.agree();
    }
}

impl App {
    /// The files of scenarios, as they are listed: those of a folder are typed
    /// in, and those that came with an example are read.
    pub(super) fn scenario_files(&self) -> Vec<Entry> {
        let mark = if self.scenario_path("").is_some() {
            Mark::Edited
        } else {
            Mark::Read
        };
        // Why they cannot be read is said where they are played.
        let all = self.scenario_texts().unwrap_or_default();
        let entry = |(name, text)| Entry {
            name,
            what: super::What::Scenario,
            mark,
            text,
        };
        all.into_iter().map(entry).collect()
    }

    /// Where a file of scenarios is, for a project of a folder.
    #[cfg(not(target_arch = "wasm32"))]
    fn scenario_path(&self, name: &str) -> Option<PathBuf> {
        let project = self.file.as_ref().and_then(crate::follow::File::path);
        project.map(|project| project.with_file_name(name))
    }

    #[cfg(target_arch = "wasm32")]
    #[allow(clippy::unused_self)] // The page has no folder.
    fn scenario_path(&self, _: &str) -> Option<PathBuf> {
        None
    }

    /// Keeps what was typed in a scenario, once the typing stops for a moment.
    pub(super) fn keep_scenario(&mut self, ctx: &egui::Context) {
        if self.files.writing.is_due(self.now) {
            self.keep_scenario_now();
        }
        if self.files.writing.typed.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(QUIET));
        }
    }

    fn keep_scenario_now(&mut self) {
        self.files.writing.keep(self.now);
        // The files as they were listed have what it had before.
        self.files.listed = None;
    }

    /// Goes from the text of the scenarios to playing them.
    pub(super) fn play_scenarios(&mut self) {
        self.keep_scenario_now();
        self.open_scenarios();
    }

    /// A scenario, and under it what is wrong with it.
    pub(super) fn scenario_page(&mut self, ui: &mut Ui, entry: &Entry, wide: f32) {
        let may_type = self.github.account.is_some();
        let path = self.scenario_path(&entry.name).filter(|_| may_type);
        if let Some(path) = path.clone() {
            if self.files.writing.path.as_ref() != Some(&path) {
                // The one that leaves is kept first.
                self.keep_scenario_now();
            }
            self.files.writing.follow(path, &entry.text);
        }
        let is_typed = path.is_some();
        let text = if is_typed {
            &self.files.writing.text
        } else {
            &entry.text
        };
        let name = crate::scenarios::stem(&entry.name);
        let flaws = read(text, name, &self.sim.opened.project, tr).err();
        let flaw = flaws.and_then(|flaws| flaws.into_iter().next());
        let is_split = is_typed && self.files.writing.other.is_some();
        let foot = match (is_split, wide < 400.0) {
            (false, _) => 44.0,
            (true, false) => 76.0,
            (true, true) => 112.0,
        };
        let gap = ui.spacing().item_spacing.y;
        let size = vec2(wide, (ui.available_height() - foot - gap).max(60.0));
        let line = flaw.as_ref().map(|flaw| flaw.line.saturating_sub(1));
        let Files { writing, view, .. } = &mut self.files;
        let text = if is_typed {
            Text::Edit(&mut writing.text)
        } else {
            Text::Read(&entry.text)
        };
        let shown = ui.push_id(&entry.name, |ui| {
            text_view(ui, view, text, Language::Yaml, size, line)
        });
        if shown.inner.changed {
            writing.typed = Some(self.now);
        }
        if is_split {
            self.scenario_split(ui);
            return;
        }
        let t = theme::of(ui);
        let writing = &self.files.writing;
        let trouble = writing.trouble.as_ref().filter(|_| is_typed);
        let (sign, ink, said) = if let Some(why) = trouble {
            (icon::WARNING, t.danger, why.clone())
        } else if let Some(flaw) = &flaw {
            let line = tr("Line", "Linha");
            let said = format!("{line} {}: {}", flaw.line, flaw.said);
            (icon::WARNING, t.danger, said)
        } else if !is_typed {
            let said = tr("It can be played.", "Dá pra tocar.");
            (icon::INFO, t.ok, said.to_owned())
        } else if writing.typed.is_some() {
            let said = tr("Going in the file…", "Indo para o arquivo…");
            (icon::INFO, t.ink_dim, said.to_owned())
        } else {
            let said = tr(
                "It is in the file, and can be played.",
                "Está no arquivo, e dá pra tocar.",
            );
            (icon::INFO, t.ok, said.to_owned())
        };
        let row = ui.horizontal_top(|ui| {
            ui.set_min_height(24.0);
            let sign = egui::RichText::new(sign).font(theme::icons(15.0));
            ui.label(sign.color(ink));
            let said = egui::RichText::new(said).font(theme::medium(12.0));
            let label = egui::Label::new(said.color(t.ink)).wrap();
            ui.add(label.sense(Sense::click()))
        });
        // The line that is wrong comes into sight when asked for.
        if row.inner.clicked()
            && let Some(line) = line
        {
            self.files.view.go_to(line);
        }
    }

    /// Both changed, the text and the file: which of them stays is asked.
    fn scenario_split(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        let said = tr(
            "The file changed while this text had something typed that was not in it. Which of \
             the two stays?",
            "O arquivo mudou enquanto este texto tinha algo digitado que não estava nele. Qual \
             dos dois fica?",
        );
        ui.add(egui::Label::new(egui::RichText::new(said).color(t.warn)).wrap());
        ui.horizontal_wrapped(|ui| {
            let writing = &mut self.files.writing;
            let file = tr("Keep the file", "Ficar com o arquivo");
            if theme::button(ui, icon::RESTART, file, t.ink).clicked()
                && let Some(other) = writing.other.take()
            {
                writing.text = other;
                writing.agree();
            }
            let mine = tr("Keep my text", "Ficar com o meu texto");
            if theme::button(ui, icon::NEXT, mine, t.ink).clicked()
                && let Some(other) = writing.other.take()
            {
                writing.agreed = other;
                self.keep_scenario_now();
            }
        });
    }
}

#[cfg(test)]
mod tests;

//! A project in a file on this computer, and noticing when it changes: an
//! assistant builds it again and again, and the window shows each one.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use eframe::egui;

use crate::{App, Opened, text::tr};

/// When the project, its program and the source of it were last written.
type Stamp = [Option<SystemTime>; 3];

/// A project file that is followed.
#[derive(Debug)]
pub(crate) struct File {
    path: PathBuf,
    /// The name of its program, as the project gave it when last read.
    firmware: String,
    /// What was last put on the bench.
    shown: Stamp,
    /// What was last found not to open, so that it is said once.
    refused: Option<Stamp>,
    /// What the last look found changed: it is read once it stays so for
    /// two looks, when whoever is writing the files is done with them all.
    settling: Option<Stamp>,
    /// When to look again, in seconds of the window.
    next: f64,
}

/// What a look at the file found.
#[derive(Debug)]
pub(crate) enum Look {
    /// It is as it was.
    Same,
    /// It was written again, and this is what it holds now.
    Changed(Box<Opened>, Option<(String, String)>),
    /// It was written again and does not open: said once for each time.
    Broken(String),
}

fn text_of(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads a project and the program it names, which is beside it.
pub(crate) fn read(path: &Path) -> Result<Opened, String> {
    Opened::read(&text_of(path)?, |firmware| {
        text_of(&path.with_file_name(firmware))
    })
}

/// What the program of a project was made from, when that is beside it with
/// the same name: the name of the file and its text.
pub(crate) fn source(path: &Path, firmware: &str) -> Option<(String, String)> {
    let name = Path::new(firmware).with_extension("c");
    let text = std::fs::read_to_string(path.with_file_name(&name)).ok()?;
    Some((name.to_string_lossy().into_owned(), text))
}

impl File {
    /// Follows a file that was just read.
    pub(crate) fn new(path: PathBuf, opened: &Opened) -> Self {
        let mut file = Self {
            path,
            firmware: opened.project.firmware.clone(),
            shown: Stamp::default(),
            refused: None,
            settling: None,
            next: 0.0,
        };
        file.shown = file.stamp();
        file
    }

    /// The source of the program that was read with it.
    pub(crate) fn source(&self) -> Option<(String, String)> {
        source(&self.path, &self.firmware)
    }

    fn stamp(&self) -> Stamp {
        let written = |path: PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let firmware = self.path.with_file_name(&self.firmware);
        [
            written(self.path.clone()),
            written(firmware.with_extension("c")),
            written(firmware),
        ]
    }

    /// Looks at the file, twice a second at most. `now` is the time of the
    /// window, in seconds.
    pub(crate) fn look(&mut self, now: f64) -> Look {
        if now < self.next {
            return Look::Same;
        }
        self.next = now + 0.5;
        let stamp = self.stamp();
        if stamp == self.shown || self.refused == Some(stamp) {
            self.settling = None;
            return Look::Same;
        }
        if self.settling.replace(stamp) != Some(stamp) {
            return Look::Same;
        }
        self.settling = None;
        match read(&self.path) {
            Ok(opened) => {
                self.shown = stamp;
                if opened.project.firmware != self.firmware {
                    // The program has another name now, and another file.
                    opened.project.firmware.clone_into(&mut self.firmware);
                    self.shown = self.stamp();
                }
                self.refused = None;
                let source = self.source();
                Look::Changed(Box::new(opened), source)
            }
            Err(error) => {
                self.refused = Some(stamp);
                Look::Broken(error)
            }
        }
    }
}

impl App {
    /// Follows the file the project on the bench came from.
    pub fn follow(&mut self, path: PathBuf) {
        let file = File::new(path, &self.sim.opened);
        let opened = &self.sim.opened;
        self.github.came_with(&opened.program, file.source());
        self.file = Some(file);
    }

    /// Looks at the file that is followed, and puts on the bench what it
    /// holds now when it was written again.
    pub(crate) fn watch(&mut self, ctx: &egui::Context) {
        let Some(file) = &mut self.file else {
            return;
        };
        // Nothing may be moving in the window, and the file is still looked at.
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        match file.look(self.now) {
            Look::Same => {}
            Look::Broken(error) => self.tell(&error),
            Look::Changed(opened, source) => self.rebuilt(*opened, source),
        }
    }

    /// The file was written again. What was on the bench can be had back with
    /// undo, with the program that is there now.
    fn rebuilt(&mut self, mut opened: Opened, source: Option<(String, String)>) {
        let before = self.sim.opened.project.clone();
        if opened.project.repository.is_none() {
            // Where it is kept on GitHub is known here, and the file does not
            // say it: it stays the same project, in the same repository.
            opened.project.repository.clone_from(&before.repository);
            opened.project.source.clone_from(&before.source);
        }
        let same_program = opened.program == self.sim.opened.program;
        if opened.project == before && same_program {
            return;
        }
        match &opened.project.repository {
            Some(at) => self.github.remember(at, &opened.program, source),
            None => self.github.came_with(&opened.program, source),
        }
        let is_other = opened.project != before;
        if let Err(error) = self.sim.open(opened) {
            self.tell(&error);
            return;
        }
        self.carry = None;
        self.settle();
        if is_other {
            self.remember(before);
        }
        self.tell(tr(
            "The file changed: this is how it is now.",
            "O arquivo mudou: a bancada mostra como ele está agora.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, vec2};
    use egui_kittest::Harness;
    use protobench_project::Project;

    use super::*;
    use crate::EXAMPLES;

    /// A folder of its own with the blink example in it, as files.
    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("protobench-follow-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [.., blink] = &EXAMPLES;
        std::fs::write(folder.join("lamp.json"), blink.project).unwrap();
        std::fs::write(folder.join("blink.hex"), blink.hex).unwrap();
        folder.join("lamp.json")
    }

    /// Writes the project again with one part less.
    fn rebuild(path: &Path) -> Project {
        let mut project = Project::read(&std::fs::read_to_string(path).unwrap()).unwrap();
        project.remove_part(project.parts.len() - 1);
        std::fs::write(path, project.write().unwrap()).unwrap();
        project
    }

    #[test]
    fn a_file_written_again_is_read_once_it_is_still() {
        let path = folder("still");
        let opened = read(&path).unwrap();
        let mut file = File::new(path.clone(), &opened);
        assert_eq!(file.source(), None);
        assert!(matches!(file.look(1.0), Look::Same));

        let rebuilt = rebuild(&path);
        // Too soon to look, then seen once, then seen to be still.
        assert!(matches!(file.look(1.2), Look::Same));
        assert!(matches!(file.look(2.0), Look::Same));
        let Look::Changed(now, source) = file.look(3.0) else {
            panic!("it was written again");
        };
        assert_eq!(now.project, rebuilt);
        assert_eq!(source, None);
        assert!(matches!(file.look(4.0), Look::Same));

        // What does not open is said once, and what it was made from is found.
        std::fs::write(&path, "{").unwrap();
        std::fs::write(path.with_file_name("blink.c"), "int main(void) {}").unwrap();
        assert!(matches!(file.look(5.0), Look::Same));
        assert!(matches!(file.look(6.0), Look::Broken(_)));
        assert!(matches!(file.look(7.0), Look::Same));
        std::fs::write(&path, rebuilt.write().unwrap()).unwrap();
        assert!(matches!(file.look(8.0), Look::Same));
        let Look::Changed(_, source) = file.look(9.0) else {
            panic!("it opens again");
        };
        let source = source.unwrap();
        assert_eq!(source.0, "blink.c");
        assert_eq!(source.1, "int main(void) {}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_window_shows_a_file_as_an_assistant_builds_it_again() {
        let path = folder("window");
        let file = path.clone();
        let mut harness = Harness::builder()
            .with_size(vec2(1360.0, 860.0))
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| {
                let mut app = App::new(cc, read(&file).unwrap()).unwrap();
                app.follow(file);
                app
            });
        harness.run_steps(6);
        let before = harness.state().sim.opened.project.clone();
        assert_eq!(harness.state().past, []);

        let rebuilt = rebuild(&path);
        harness.run_steps(80);
        let app = harness.state();
        assert_eq!(app.sim.opened.project, rebuilt);
        assert_eq!(app.sim.scene.bodies.len(), rebuilt.parts.len());
        assert_eq!(app.sim.error, None);
        // What was there comes back with undo.
        assert_eq!(app.past, std::slice::from_ref(&before));
        crate::app::tests::picture(&mut harness, "followed.png");
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, before);

        // The file as it is does not come back by itself, and one written
        // again does.
        harness.run_steps(80);
        assert_eq!(harness.state().sim.opened.project, before);
        let again = rebuild(&path);
        harness.run_steps(80);
        assert_eq!(harness.state().sim.opened.project, again);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

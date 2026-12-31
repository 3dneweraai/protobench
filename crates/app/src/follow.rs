//! A project in a file on this computer, and noticing when it changes: an
//! assistant builds it again and again, and the window shows each one. And
//! the other way: what a hand changes on the bench is kept in the file, where
//! the assistant reads it.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::SystemTime,
};

use eframe::egui;
use protobench_project::{Last, Project};

use crate::{App, Opened, live, text::tr};

/// How long the bench stays as a hand left it before the file is written,
/// in seconds: a slider that is still moving writes nothing.
const QUIET: f64 = 0.6;
/// How often the file is looked at, in seconds. What was written again is on
/// the bench two looks after.
const LOOK: f64 = 0.25;

/// When the project, the source of its program, as a sketch and in C, and the
/// program were last written, and how long each is: two writes can be too
/// close for a clock to tell apart.
type Stamp = [Option<(SystemTime, u64)>; 4];

/// How the file a program was made from ends: an Arduino sketch, or plain C.
pub(crate) const ENDINGS: [&str; 2] = ["ino", "c"];

/// What a program was made from, when that is known: the name of the file
/// and its text.
type Source = Option<(String, String)>;

/// A project file that is followed.
#[derive(Debug)]
pub(crate) struct File {
    path: PathBuf,
    /// The one name of it, by which an assistant says it is on it.
    pub(crate) key: String,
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
    /// The project and its program as the file and the bench last had them
    /// alike.
    agreed: Opened,
    /// Projects that were put on the bench in place of this one, an example
    /// or one from GitHub: the file is not theirs to be written over.
    others: Vec<Project>,
    /// Whether one of them, or what came of it, is on the bench now.
    apart: bool,
    /// What a hand left on the bench that is not in the file yet, and since
    /// when it is so.
    waiting: Option<(Opened, f64)>,
    /// When it became so, by the clock the file has its time from.
    touched: SystemTime,
    /// What could not be written, so that it is said once.
    failed: Option<Opened>,
    /// Whether a program was built in the window that is not beside the file
    /// yet: what it was made from is written even when the program came out
    /// the same.
    built: bool,
    /// Whether it was said that the file is written.
    told: bool,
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

/// A text that is written beside the file it is for, and has not taken its
/// place yet: dropped, it is as if it never was.
#[derive(Debug)]
pub(crate) struct Staged {
    beside: PathBuf,
    path: PathBuf,
}

impl Staged {
    /// Takes the place of the file, at once.
    pub(crate) fn put(self) -> Result<(), String> {
        std::fs::rename(&self.beside, &self.path)
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.beside);
    }
}

/// Writes a text beside a file, all of it, ready to take its place.
pub(crate) fn stage(path: &Path, text: &str) -> Result<Staged, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let there = std::fs::metadata(path).ok().map(|file| file.permissions());
    if there.as_ref().is_some_and(std::fs::Permissions::readonly) {
        return Err(format!("{}: it is not to be written", path.display()));
    }
    // A link stays one: what it leads to is what is written.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (process, count) = (std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    let beside = path.with_file_name(format!(".{name}.{process}-{count}.writing"));
    let staged = Staged { beside, path };
    std::fs::write(&staged.beside, text).map_err(said)?;
    if let Some(there) = there {
        // Who may read it stays as it was.
        std::fs::set_permissions(&staged.beside, there).map_err(said)?;
    }
    Ok(staged)
}

/// Writes a text over a file, whole or not at all: whoever reads the file
/// meanwhile finds the one or the other.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    stage(path, text)?.put()
}

/// Writes a project over its file.
fn save(path: &Path, project: &Project) -> Result<(), String> {
    let text = project.write().map_err(|e| e.to_string())?;
    write_whole(path, &(text + "\n"))
}

/// Whether a name is that of a file and nothing else: no folder, no way out
/// of the one the project is in.
pub(crate) fn is_plain(name: &str) -> bool {
    Path::new(name).file_name().and_then(|plain| plain.to_str()) == Some(name)
}

/// What the program of a project was made from, when that is beside it with
/// the same name: the name of the file and its text. Of a sketch and a
/// program in C, the one that was written last.
pub(crate) fn source(path: &Path, firmware: &str) -> Option<(String, String)> {
    let found = ENDINGS.iter().filter_map(|ending| {
        let name = Path::new(firmware).with_extension(ending);
        let file = path.with_file_name(&name);
        let text = std::fs::read_to_string(&file).ok()?;
        let written = std::fs::metadata(&file).and_then(|file| file.modified());
        Some((written.ok(), name.to_string_lossy().into_owned(), text))
    });
    // Of two written at once, the first: `max_by_key` would take the last.
    let newest = found.reduce(|kept, next| if next.0 > kept.0 { next } else { kept });
    newest.map(|(_, name, text)| (name, text))
}

impl File {
    /// Follows a file that was just read.
    pub(crate) fn new(path: PathBuf, opened: &Opened) -> Self {
        let mut file = Self {
            key: live::key(&path),
            path,
            firmware: opened.project.firmware.clone(),
            shown: Stamp::default(),
            refused: None,
            settling: None,
            next: 0.0,
            agreed: opened.clone(),
            others: Vec::new(),
            apart: false,
            waiting: None,
            touched: SystemTime::now(),
            failed: None,
            built: false,
            told: false,
        };
        file.shown = file.stamp();
        file
    }

    /// Whether a hand changed the bench after the file was last written.
    fn is_hand_last(&self, bench: &Opened) -> bool {
        match (&self.waiting, self.shown[0]) {
            (Some((waiting, _)), Some((written, _))) if waiting == bench => self.touched > written,
            // Only just, so that nobody saw it yet.
            _ => true,
        }
    }

    /// The bench has what the file holds, as far as it goes: what more it
    /// has is of a hand, and goes in the file later.
    fn agree(&mut self, held: &Opened) {
        self.agreed.clone_from(held);
        self.apart = false;
        self.waiting = None;
    }

    /// Another project is about to take the place of this one on the bench.
    /// `source` answers what the program on the bench was made from.
    fn leave(&mut self, bench: &Opened, other: &Project, source: impl FnOnce() -> Source) {
        // What was changed a moment ago is of the file still.
        if !self.apart && (*bench != self.agreed || self.built) {
            let _ = self.write(bench, source);
        }
        self.others.retain(|known| known != other);
        self.others.push(other.clone());
        if self.others.len() > 8 {
            self.others.remove(0);
        }
    }

    /// Something was put on the bench: the project of the file, another one,
    /// or what came of either.
    fn put(&mut self, bench: &Project) {
        if *bench == self.agreed.project {
            self.apart = false;
        } else if self.others.contains(bench) {
            self.apart = true;
        }
    }

    /// Another project was on the bench before this file came, and can come
    /// back to it.
    pub(crate) fn beside(&mut self, other: Project) {
        self.others.push(other);
    }

    /// What a program built in the window for the project of this file is
    /// called: as the file is, the way an assistant names it. `None` when
    /// what is on the bench is not the project of the file.
    pub(crate) fn program_name(&self) -> Option<String> {
        let name = self.path.with_extension("hex");
        let name = name.file_name()?.to_str()?.to_owned();
        (!self.apart).then_some(name)
    }

    /// A program was built in the window for the project of this file: it
    /// is written beside it, with what it was made from.
    pub(crate) fn built(&mut self) {
        self.built = !self.apart;
    }

    /// Keeps in the file what a hand changed on the bench, once that stayed
    /// as it is for a while. Answers how it went when it was tried.
    fn keep(
        &mut self,
        bench: &Opened,
        source: impl FnOnce() -> Source,
        now: f64,
    ) -> Option<Result<(), String>> {
        if self.apart || *bench == self.agreed && !self.built {
            self.waiting = None;
            return None;
        }
        let since = match &self.waiting {
            Some((waiting, since)) if waiting == bench => *since,
            _ => {
                self.waiting = Some((bench.clone(), now));
                self.touched = SystemTime::now();
                now
            }
        };
        if now - since < QUIET || self.failed.as_ref() == Some(bench) {
            return None;
        }
        self.write(bench, source)
    }

    /// Writes the file, unless someone else wrote it since it was read: that
    /// is read first, and is what goes on the bench.
    fn write(
        &mut self,
        bench: &Opened,
        source: impl FnOnce() -> Source,
    ) -> Option<Result<(), String>> {
        // An assistant is not in the middle of writing them.
        let _alone = live::hold(&self.path);
        if self.stamp() != self.shown {
            return None;
        }
        let written = self.save(bench, source);
        match &written {
            Ok(()) => {
                // The program may have another name now, and another file.
                bench.project.firmware.clone_into(&mut self.firmware);
                self.shown = self.stamp();
                self.agree(bench);
                self.failed = None;
                self.built = false;
            }
            Err(_) => self.failed = Some(bench.clone()),
        }
        Some(written)
    }

    /// Writes what the bench has that the file has not: the program and what
    /// it was made from first, then the project that names them.
    fn save(&self, bench: &Opened, source: impl FnOnce() -> Source) -> Result<(), String> {
        let beside = |name: &str| {
            if is_plain(name) {
                Ok(self.path.with_file_name(name))
            } else {
                Err(format!("{name}: a program is kept beside its project"))
            }
        };
        let is_other = bench.program != self.agreed.program;
        if is_other {
            let path = beside(&bench.project.firmware)?;
            // A file that already holds this program stays as it was written.
            let there = std::fs::read_to_string(&path).ok();
            let there = there.and_then(|hex| protobench_engine_avr::parse_hex(&hex).ok());
            if there.as_ref() != Some(&bench.program) {
                write_whole(&path, &protobench_publish::write_hex(&bench.program))?;
            }
        }
        if (is_other || self.built)
            && let Some((name, text)) = source()
        {
            write_whole(&beside(&name)?, &text)?;
        }
        if bench.project != self.agreed.project {
            save(&self.path, &bench.project)?;
        }
        Ok(())
    }

    /// The name of the file, to say.
    fn name(&self) -> String {
        let name = self.path.file_name().unwrap_or(self.path.as_os_str());
        name.to_string_lossy().into_owned()
    }

    /// The names of its folder and of the file itself, while the project on
    /// the bench is the one of the file.
    pub(crate) fn names(&self) -> Option<(String, String)> {
        let folder = self.path.parent().and_then(Path::file_name);
        let folder = folder.map(|name| name.to_string_lossy().into_owned());
        (!self.apart).then(|| (folder.unwrap_or_default(), self.name()))
    }

    /// Where the file is, while the project on the bench is the one of it.
    pub(crate) fn path(&self) -> Option<&Path> {
        (!self.apart).then_some(self.path.as_path())
    }

    /// The source of the program that was read with it.
    pub(crate) fn source(&self) -> Option<(String, String)> {
        source(&self.path, &self.firmware)
    }

    fn stamp(&self) -> Stamp {
        let written = |path: PathBuf| {
            let file = std::fs::metadata(path).ok()?;
            Some((file.modified().ok()?, file.len()))
        };
        let firmware = self.path.with_file_name(&self.firmware);
        let [sketch, c] = ENDINGS.map(|ending| written(firmware.with_extension(ending)));
        [written(self.path.clone()), sketch, c, written(firmware)]
    }

    /// Looks at the file, four times a second at most. `now` is the time of the
    /// window, in seconds.
    pub(crate) fn look(&mut self, now: f64) -> Look {
        if now < self.next {
            return Look::Same;
        }
        self.next = now + LOOK;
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
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK));
        match file.look(self.now) {
            Look::Same => {}
            Look::Broken(error) => self.tell(&error),
            Look::Changed(opened, source) => self.rebuilt(*opened, source),
        }
        self.write_back(ctx);
    }

    /// Keeps in the file what a hand changed, once the hand is off it.
    fn write_back(&mut self, ctx: &egui::Context) {
        let is_busy = self.carry.is_some() || self.grabbed.is_some();
        if is_busy || ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let Some(file) = &mut self.file else {
            return;
        };
        let (github, bench) = (&self.github, &self.sim.opened);
        let source = || github.source_of(&bench.project, &bench.program);
        match file.keep(bench, source, self.now) {
            None => {}
            Some(Err(error)) => self.tell(&error),
            Some(Ok(())) => {
                if !std::mem::replace(&mut file.told, true) {
                    let kept = tr(
                        "What you change is kept in",
                        "O que você muda fica guardado em",
                    );
                    let read = tr("where an assistant reads it", "onde um assistente lê");
                    let said = format!("{kept} {}, {read}.", file.name());
                    self.tell(&said);
                }
            }
        }
    }

    /// Another project is about to be put on the bench in place of this
    /// one: the file stays with its own.
    pub(crate) fn leave_file(&mut self, other: &Project) {
        let (github, bench) = (&self.github, &self.sim.opened);
        if let Some(file) = &mut self.file {
            let source = || github.source_of(&bench.project, &bench.program);
            file.leave(bench, other, source);
        }
    }

    /// Something was put on the bench.
    pub(crate) fn file_put(&mut self) {
        if let Some(file) = &mut self.file {
            file.put(&self.sim.opened.project);
        }
    }

    /// The file was written again: what changed in it goes on the bench, and
    /// what a hand changed there meanwhile, and is not in the file yet, stays.
    /// Of what both changed, the last one stays.
    ///
    /// Undo is of the hand at the window. What an assistant did is not taken
    /// back by it: it goes in every version undo would bring back. Written by
    /// anything else, what was on the bench can be had back with undo.
    fn rebuilt(&mut self, mut opened: Opened, source: Option<(String, String)>) {
        let before = self.sim.opened.clone();
        let Some(file) = &mut self.file else {
            return;
        };
        let (is_apart, agreed) = (file.apart, file.agreed.clone());
        let written = file.shown.iter().flatten().map(|(written, _)| *written);
        let written = live::milliseconds(written.max().unwrap_or(SystemTime::UNIX_EPOCH));
        let last = if file.is_hand_last(&before) {
            Last::Ours
        } else {
            Last::Theirs
        };
        if opened.project.repository.is_none() {
            // Where it is kept on GitHub is known here, and the file does not
            // say it: it stays the same project, in the same repository.
            let was = &before.project;
            opened.project.repository.clone_from(&was.repository);
            opened.project.source.clone_from(&was.source);
        }
        file.agree(&opened);
        match &opened.project.repository {
            Some(at) if opened != before => {
                self.github.remember(at, &opened.program, source.clone());
            }
            _ => self.github.came_with(&opened.program, source.clone()),
        }
        let (mut whole, mut lost) = if is_apart {
            (opened.clone(), Vec::new())
        } else {
            Opened::weave(&agreed, &before, &opened, last)
        };
        if whole != before
            && let Err(error) = self.sim.open(whole.clone())
        {
            // The two do not go together: the file does by itself, or that
            // is what is said.
            if let Err(error) = self.sim.open(opened.clone()) {
                if let Some(file) = &mut self.file {
                    file.agree(&before);
                }
                self.tell(&error);
                return;
            }
            whole = opened.clone();
            lost = vec![error];
        }
        let is_kept = whole.program == before.program;
        if let Some(file) = &mut self.file {
            // A program built here is still to be written, unless another
            // one took its place.
            file.built &= is_kept;
        }
        let is_writing = if is_kept {
            // What it was made from may have been written again.
            self.code.ask_again();
            false
        } else {
            self.code.stay(&before.program, &whole.program, source)
        };
        if whole == before {
            return;
        }
        if is_apart {
            // Another project was there: nothing of it is held any more.
            self.settle();
        } else {
            self.settle_as(&before.project);
        }
        let is_with = !is_apart && self.is_of_assistant(written);
        if is_with {
            self.assistant_did(&agreed, &opened, &before);
        } else {
            self.remember(before);
        }
        if !lost.is_empty() {
            let what = tr(
                "This of yours has no place left, for its holes are taken now:",
                "Isto seu ficou sem lugar, porque os furos foram ocupados agora:",
            );
            self.tell(&format!("{what} {}.", lost.join(", ")));
        } else if is_writing {
            self.tell(tr(
                "There is another program on the bench. The code you are writing stays: build it \
                 to put yours there.",
                "Tem outro programa na bancada. O código que você está escrevendo fica: compile \
                 para pôr o seu.",
            ));
        } else if !is_with {
            self.tell(tr(
                "The file changed: this is how it is now.",
                "O arquivo mudou: a bancada mostra como ele está agora.",
            ));
        }
    }
}

impl Opened {
    /// Puts together what two hands did to a project since it was `base`,
    /// with its program: one that only one of them changed is the one that
    /// stays, and of two, the last. Answers also what had no place left.
    pub(crate) fn weave(
        base: &Self,
        ours: &Self,
        theirs: &Self,
        last: Last,
    ) -> (Self, Vec<String>) {
        let merged = Project::merge(&base.project, &ours.project, &theirs.project, last);
        let mut project = merged.project;
        // A program goes with its name and with what it was made from.
        let of = |one: &Self| {
            let named = &one.project;
            (
                named.firmware.clone(),
                named.source.clone(),
                one.program.clone(),
            )
        };
        let (was, own) = (of(base), of(ours));
        let is_ours = own != was && (of(theirs) == was || last == Last::Ours);
        let made = if is_ours { ours } else { theirs };
        project.firmware.clone_from(&made.project.firmware);
        project.source.clone_from(&made.project.source);
        let program = made.program.clone();
        (Self { project, program }, merged.lost)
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
    fn a_text_takes_the_place_of_a_file_whole_or_not_at_all() {
        let path = folder("whole");
        let names = || {
            let files = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten();
            let mut names: Vec<_> = files.map(|file| file.file_name()).collect();
            names.sort();
            names
        };
        let before = names();
        // Until it is put there nothing changed, and let go of it leaves nothing.
        let was = std::fs::read_to_string(&path).unwrap();
        drop(stage(&path, "new").unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), was);
        assert_eq!(names(), before);
        #[cfg(unix)]
        {
            // Who may read it, and a link that leads to it, stay as they were.
            use std::os::unix::fs::PermissionsExt;
            let only_mine = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&path, only_mine).unwrap();
            let link = path.with_file_name("link.json");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            write_whole(&link, "by the link").unwrap();
            assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "by the link");
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            std::fs::remove_file(link).unwrap();
        }
        write_whole(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(names(), before);
        // What cannot be written leaves nothing behind either.
        assert!(write_whole(&path.join("under-a-file"), "x").is_err());
        assert_eq!(names(), before);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// A sketch beside the project is what its program was made from, as a
    /// program in C is: of the two, the one written last.
    #[test]
    fn the_source_of_a_program_is_a_sketch_or_plain_c() {
        let path = folder("sketch");
        let opened = read(&path).unwrap();
        let mut file = File::new(path.clone(), &opened);
        assert_eq!(file.source(), None);
        let written = |name: &str, text: &str, seconds: u64| {
            let at = path.with_file_name(name);
            std::fs::write(&at, text).unwrap();
            let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
            let file = std::fs::File::options().write(true).open(at).unwrap();
            file.set_modified(when).unwrap();
        };
        // A sketch written beside it is noticed, as the project written again is.
        written("blink.ino", "void setup() {}\nvoid loop() {}\n", 2_000);
        assert!(matches!(file.look(1.0), Look::Same));
        let Look::Changed(_, source) = file.look(2.0) else {
            panic!("the sketch was written");
        };
        let sketch = (
            "blink.ino".to_owned(),
            "void setup() {}\nvoid loop() {}\n".to_owned(),
        );
        assert_eq!(source, Some(sketch.clone()));
        // An older program in C beside it is not what made this one.
        written("blink.c", "int main(void) {}", 1_000);
        assert_eq!(file.source(), Some(sketch));
        // And a newer one is.
        written("blink.c", "int main(void) {}", 3_000);
        let c = ("blink.c".to_owned(), "int main(void) {}".to_owned());
        assert_eq!(file.source(), Some(c));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_a_hand_changes_is_kept_in_the_file_and_another_project_is_not() {
        let path = folder("kept");
        let opened = read(&path).unwrap();
        let mut file = File::new(path.clone(), &opened);
        let on_file = || Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let on = |project: &Project| Opened {
            project: project.clone(),
            program: opened.program.clone(),
        };
        let none = || None;
        // As it was read, there is nothing to write.
        assert_eq!(file.keep(&on(&opened.project), none, 1.0), None);

        // A hand takes a part away: it is written once it stayed so a while.
        let mut bench = opened.project.clone();
        bench.remove_part(2);
        file.put(&bench);
        assert_eq!(file.keep(&on(&bench), none, 2.0), None);
        assert_eq!(file.keep(&on(&bench), none, 2.5), None);
        assert_eq!(on_file(), opened.project);
        assert_eq!(file.keep(&on(&bench), none, 3.1), Some(Ok(())));
        assert_eq!(on_file(), bench);
        // What the window wrote itself is not a file written again.
        assert!(matches!(file.look(4.0), Look::Same));
        assert!(matches!(file.look(5.0), Look::Same));
        assert_eq!(file.keep(&on(&bench), none, 5.0), None);

        // An example takes its place, and is changed: the file stays as it is.
        let [example, ..] = &EXAMPLES;
        let example = Project::read(example.project).unwrap();
        file.leave(&on(&bench), &example, none);
        file.put(&example);
        let mut changed = example.clone();
        changed.remove_part(0);
        file.put(&changed);
        assert_eq!(file.keep(&on(&changed), none, 8.0), None);
        assert_eq!(file.keep(&on(&changed), none, 10.0), None);
        // Undo brings back the project of the file, and redo the example.
        file.put(&example);
        file.put(&bench);
        file.put(&example);
        assert_eq!(file.keep(&on(&example), none, 12.0), None);
        assert_eq!(file.keep(&on(&example), none, 14.0), None);
        assert_eq!(on_file(), bench);

        // Back on the project of the file, a hand changes it again.
        file.put(&bench);
        let mut more = bench.clone();
        more.remove_part(1);
        file.put(&more);
        assert_eq!(file.keep(&on(&more), none, 20.0), None);
        assert_eq!(file.keep(&on(&more), none, 21.5), Some(Ok(())));
        assert_eq!(on_file(), more);

        // Someone else wrote the file meanwhile: that is not written over.
        let theirs = rebuild(&path);
        let mut mine = more.clone();
        mine.name = "Mine".to_owned();
        assert_eq!(file.keep(&on(&mine), none, 30.0), None);
        assert_eq!(file.keep(&on(&mine), none, 32.0), None);
        assert_eq!(on_file(), theirs);
        // And a change made a moment before another project comes is kept.
        let Look::Same = file.look(33.0) else {
            panic!("seen once, not read yet");
        };
        let Look::Changed(now, _) = file.look(34.0) else {
            panic!("it was written again");
        };
        file.agree(&now);
        let mut last = now.project.clone();
        last.name = "Last".to_owned();
        file.put(&last);
        assert_eq!(file.keep(&on(&last), none, 35.0), None);
        file.leave(&on(&last), &example, none);
        assert_eq!(on_file(), last);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_program_built_in_the_window_is_written_beside_the_file() {
        let path = folder("built");
        let opened = read(&path).unwrap();
        let mut file = File::new(path.clone(), &opened);
        let beside = |name: &str| std::fs::read_to_string(path.with_file_name(name)).ok();
        let on_file = || read(&path).unwrap();
        let source = |text: &str| Some(("lamp.c".to_owned(), text.to_owned()));
        // It is called as the file is, the way an assistant names it.
        assert_eq!(file.program_name().as_deref(), Some("lamp.hex"));

        // The window builds: the program, its source, and the project that
        // names them are written, once the bench stayed so a while.
        let mut built = opened.clone();
        built.project.firmware = "lamp.hex".to_owned();
        built.program = vec![0x0000, 0xCFFF];
        file.built();
        file.put(&built.project);
        let text = "int main(void) { for (;;) {} }";
        assert_eq!(file.keep(&built, || source(text), 1.0), None);
        assert_eq!(beside("lamp.hex"), None);
        assert_eq!(file.keep(&built, || source(text), 2.5), Some(Ok(())));
        assert_eq!(on_file(), built);
        assert_eq!(beside("lamp.c").as_deref(), Some(text));
        assert_eq!(file.source(), source(text));
        // The program it had before is left as it was.
        let [.., blink] = &EXAMPLES;
        assert_eq!(beside("blink.hex").as_deref(), Some(blink.hex));
        // What the window wrote itself is not a file written again.
        assert!(matches!(file.look(4.0), Look::Same));
        assert!(matches!(file.look(5.0), Look::Same));
        assert_eq!(file.keep(&built, || panic!("nothing to write"), 6.0), None);

        // Built again with only a comment changed, the program is the same
        // and its source is not.
        let comment = "// On.\nint main(void) { for (;;) {} }";
        file.built();
        assert_eq!(file.keep(&built, || source(comment), 7.0), None);
        assert_eq!(file.keep(&built, || source(comment), 8.5), Some(Ok(())));
        assert_eq!(beside("lamp.c").as_deref(), Some(comment));
        assert_eq!(on_file(), built);

        // Undo brings another program back: that is written too, with
        // what it was made from when that is known.
        let mut undone = built.clone();
        undone.program = vec![0xCFFF];
        file.put(&undone.project);
        assert_eq!(file.keep(&undone, || source(text), 10.0), None);
        assert_eq!(file.keep(&undone, || source(text), 11.5), Some(Ok(())));
        assert_eq!(on_file(), undone);
        assert_eq!(beside("lamp.c").as_deref(), Some(text));

        // With another project on the bench, nothing built there is of the
        // file, and nothing is written.
        let [example, ..] = &EXAMPLES;
        let example = Project::read(example.project).unwrap();
        file.leave(&undone, &example, || None);
        file.put(&example);
        assert_eq!(file.program_name(), None);
        file.built();
        let other = Opened {
            project: example,
            program: vec![0x0001, 0xCFFF],
        };
        assert_eq!(file.keep(&other, || source("int x;"), 20.0), None);
        assert_eq!(file.keep(&other, || source("int x;"), 22.0), None);
        assert_eq!(on_file(), undone);

        // A program is kept beside its project, and nowhere else.
        file.put(&undone.project);
        let mut outside = undone.clone();
        outside.project.firmware = "../outside.hex".to_owned();
        outside.program = vec![0x0002, 0xCFFF];
        assert_eq!(file.keep(&outside, || None, 30.0), None);
        assert!(matches!(file.keep(&outside, || None, 32.0), Some(Err(_))));
        assert!(
            !path
                .parent()
                .unwrap()
                .with_file_name("outside.hex")
                .exists()
        );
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
        let past: Vec<&Project> = app.past.iter().map(|step| &step.project).collect();
        assert_eq!(past, [&before]);
        crate::app::tests::picture(&mut harness, "followed.png");
        harness.state_mut().undo();
        harness.run_steps(2);
        assert_eq!(harness.state().sim.opened.project, before);

        // What a hand brought back is kept in the file, where the assistant
        // reads it, and the window says so.
        let on_file = || Project::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(on_file(), rebuilt);
        harness.run_steps(90);
        assert_eq!(harness.state().sim.opened.project, before);
        assert_eq!(on_file(), before);
        let said = harness.state().said.clone().unwrap_or_default().0;
        assert!(said.contains("lamp.json"), "{said}");
        // A file written again goes on the bench as before.
        let again = rebuild(&path);
        harness.run_steps(80);
        assert_eq!(harness.state().sim.opened.project, again);
        assert_eq!(on_file(), again);

        // An example put in its place leaves the file with its own project.
        let [example, ..] = &EXAMPLES;
        let example = Project::read(example.project).unwrap();
        harness.state_mut().turn_to(example.clone());
        harness.run_steps(90);
        assert_eq!(harness.state().sim.opened.project, example);
        assert_eq!(on_file(), again);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

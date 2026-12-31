//! The versions of the project on the bench, kept on this computer while it
//! is on no repository: there GitHub remembers them.
//!
//! A version is kept once the bench has been still for a while, as a project
//! goes to GitHub, and what is about to leave the bench is kept as it leaves.

use std::time::Duration;

use eframe::egui;
use protobench_publish::{Fetched, Saved, Saves};

use crate::{
    App, Opened,
    github::{LONGEST, QUIET, design, is_own},
    store,
};

/// Which project it is that the versions are of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The one in this file of the person's.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    File(String),
    /// The one of this name, which is in no file.
    Bench(String),
}

impl Whose {
    /// What its versions go by.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::File(key) => format!("file:{key}"),
            Self::Bench(name) => format!("bench:{name}"),
        }
    }

    /// Whether it is worth keeping: the file of a person always is, and
    /// what is only on the bench is once the person made something of it.
    fn is_worth(&self, opened: &Opened) -> bool {
        match self {
            Self::File(_) => true,
            Self::Bench(_) => is_own(&opened.project, &opened.program),
        }
    }
}

/// What the versions of a project that went to a repository go by.
pub(crate) fn there(at: &str) -> String {
    format!("at:{}", at.to_lowercase())
}

/// Keeps the versions, as time goes by.
pub(crate) struct Keeper {
    saves: Saves,
    /// The project that is on the bench, if its versions are kept here.
    whose: Option<Whose>,
    /// Whether another project was put on the bench since the last frame.
    turned: bool,
    /// Whether this one only begins: if there are versions under its name,
    /// they are of another.
    begins: bool,
    /// The last version there is of it, and what its program was made from.
    last: Option<(Opened, Option<String>)>,
    /// The bench as it was in the last frame, and what its program was made
    /// from.
    seen: Option<(Opened, Option<String>)>,
    /// How many texts of programs were heard of by then.
    heard: u64,
    /// When it last changed.
    changed: f64,
    /// Since when it is not the last version.
    since: Option<f64>,
    /// The version it just went back to, until that is kept as a new one.
    back: Option<String>,
    /// How many versions were kept so far.
    pub(crate) count: usize,
    /// Whether it could not be kept: it is tried once more as it leaves.
    owed: bool,
}

/// Whether the bench is as that version. One whose text is not known now, and
/// was then, did not change for that.
fn is_same((was, from): &(Opened, Option<String>), now: &Opened, source: Option<&str>) -> bool {
    was.program == now.program
        && design(&was.project) == design(&now.project)
        && source.is_none_or(|source| from.as_deref() == Some(source))
}

impl Keeper {
    pub(crate) fn new(saves: Saves) -> Self {
        Self {
            saves,
            whose: None,
            turned: false,
            begins: false,
            last: None,
            seen: None,
            heard: 0,
            changed: 0.0,
            since: None,
            back: None,
            count: 0,
            owed: false,
        }
    }

    /// The versions there are, to be read and named.
    pub(crate) fn saves(&self) -> &Saves {
        &self.saves
    }

    pub(crate) fn saves_mut(&mut self) -> &mut Saves {
        &mut self.saves
    }

    /// The bench just went back to a version of its own: that is a version
    /// at once.
    pub(crate) fn went_back(&mut self, version: &str) {
        self.back = Some(version.to_owned());
    }

    /// Keeps the bench of a project that GitHub has the versions of, because
    /// GitHub cannot be reached to do it.
    pub(crate) fn keep_for(&mut self, at: &str, work: &Fetched, clock: u64) {
        self.saves.save(&there(at), work, clock);
        self.count += 1;
    }

    fn newest(&self) -> Option<(Opened, Option<String>)> {
        let key = self.whose.as_ref()?.key();
        let history = self.saves.versions(&key);
        let newest = self.saves.open(&key, &history.versions.first()?.id).ok()?;
        let opened = Opened {
            project: newest.project,
            program: newest.program,
        };
        Some((opened, newest.source))
    }

    /// Another project is about to be on the bench, which may have the name
    /// of the one that leaves.
    fn turn(&mut self) {
        self.turned = true;
    }

    /// Whether time has to pass for something to be kept.
    pub(crate) fn is_waiting(&self) -> bool {
        self.since.is_some()
    }

    /// Looks at the bench. `now` is the time of the window and `clock` that
    /// of the world, both in seconds; `source` is what the program was made
    /// from, when that is known, and may be another when the number that goes
    /// with it is.
    pub(crate) fn frame(
        &mut self,
        now: f64,
        clock: u64,
        whose: Option<Whose>,
        opened: &Opened,
        (heard, source): (u64, impl FnOnce() -> Option<String>),
    ) {
        let turned = std::mem::take(&mut self.turned);
        if turned || self.whose != whose {
            // What leaves the bench is kept before it does.
            self.put_away(clock);
            self.begins = turned && whose.is_some();
            self.whose = whose;
            self.last = self.newest();
            (self.seen, self.owed) = (None, false);
        }
        let Some(whose) = &self.whose else {
            self.back = None;
            return;
        };
        let is_back = self.back.is_some();
        let is_heard = std::mem::replace(&mut self.heard, heard) == heard;
        let is_there = |(seen, _): &(Opened, _)| is_heard && seen == opened;
        if is_back || !self.seen.as_ref().is_some_and(is_there) {
            let now_is = (opened.clone(), source());
            if is_back || self.seen.as_ref() != Some(&now_is) {
                let is_last = |last| is_same(last, &now_is.0, now_is.1.as_deref());
                let is_last = self.last.as_ref().is_some_and(is_last);
                self.seen = Some(now_is);
                self.changed = now;
                if is_last && !is_back {
                    (self.begins, self.since, self.owed) = (false, None, false);
                } else if is_back || whose.is_worth(opened) {
                    self.since.get_or_insert(now);
                } else {
                    (self.since, self.owed) = (None, false);
                }
            }
        }
        let is_time = |since| now - self.changed >= QUIET || now - since >= LONGEST;
        if is_back || self.since.is_some_and(is_time) {
            self.put_away(clock);
        }
    }

    /// Keeps the bench as it was seen last, if that is no version yet.
    pub(crate) fn put_away(&mut self, clock: u64) {
        let back = self.back.take();
        let is_owed = std::mem::take(&mut self.owed);
        if self.since.take().is_none() && !is_owed {
            return;
        }
        let (Some(whose), Some((opened, source))) = (&self.whose, &self.seen) else {
            return;
        };
        let key = whose.key();
        if self.begins && !self.saves.aside(&key) {
            // They would be taken for its own.
            self.owed = true;
            return;
        }
        self.begins = false;
        let work = Fetched {
            project: opened.project.clone(),
            program: opened.program.clone(),
            source: source.clone(),
        };
        // With no room for it there will be none in a moment either: the
        // next change is tried again.
        let saved = match back {
            Some(version) => self.saves.save_back(&key, &work, clock, &version),
            None => self.saves.save(&key, &work, clock),
        };
        if saved == Saved::NotKept {
            self.owed = true;
        } else {
            self.count += 1;
            self.last = Some((opened.clone(), work.source));
        }
    }

    /// The project has another name from now on.
    fn renamed(&mut self, whose: Option<Whose>) {
        let (Some(old), Some(new)) = (&self.whose, whose) else {
            return;
        };
        if *old == new {
            return;
        }
        let key = old.key();
        if self.saves.versions(&key).versions.is_empty() {
            self.begins = true;
        } else if !self.begins {
            // Where they do not go with it, it goes on with none.
            self.begins = !self.saves.moved(&key, &new.key());
        }
        self.whose = Some(new);
    }

    /// The project is in a repository from now on, and GitHub keeps what
    /// comes. What it was before that is still here, by that address.
    fn went(&mut self, whose: &Whose, at: &str) {
        if !self.begins {
            self.saves.moved(&whose.key(), &there(at));
        }
        (self.whose, self.seen, self.since) = (None, None, None);
        self.owed = false;
    }

    /// The repository has another address from now on, and what the project
    /// was before it went there goes with it.
    pub(crate) fn moved(&mut self, from: &str, at: &str) {
        self.saves.moved(&there(from), &there(at));
    }

    /// The project is in no repository from now on. What there was under its
    /// name meanwhile is of another.
    fn came_back(&mut self, whose: &Whose, at: &str) {
        self.saves.aside(&whose.key());
        self.saves.moved(&there(at), &whose.key());
    }
}

impl App {
    /// Which project is on the bench, for its versions: none that is only
    /// being looked at, and none that GitHub has the versions of.
    pub(crate) fn whose_versions(&self) -> Option<Whose> {
        let project = &self.sim.opened.project;
        if self.visit.here || project.repository.is_some() {
            return None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(file) = self.file.as_ref().filter(|file| file.names().is_some()) {
            return Some(Whose::File(file.key.clone()));
        }
        Some(Whose::Bench(project.name.clone()))
    }

    /// Keeps a version of the project, when it is time for one.
    pub(crate) fn keep_versions(&mut self, ctx: &egui::Context) {
        self.see_versions();
        if self.saves.is_waiting() {
            // Nothing may be moving in the window, and time still has to pass.
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// Another project is about to be put on the bench. What leaves it is
    /// seen as it is now, and not as the last frame left it.
    pub(crate) fn versions_turn(&mut self) {
        self.see_versions();
        self.saves.turn();
    }

    fn see_versions(&mut self) {
        let clock = crate::when::clock();
        let whose = self.whose_versions();
        let (opened, github) = (&self.sim.opened, &self.github);
        let source = || {
            let source = github.source_of(&opened.project, &opened.program);
            source.map(|(_, text)| text)
        };
        let source = (github.heard, source);
        self.saves.frame(self.now, clock, whose, opened, source);
    }

    /// The versions of the project follow it to the name it has now.
    pub(crate) fn versions_renamed(&mut self) {
        let whose = self.whose_versions();
        self.saves.renamed(whose);
    }

    /// The versions of a project that had no repository follow it to the one
    /// it has now.
    pub(crate) fn versions_went(&mut self, whose: Option<&Whose>, at: &str) {
        if let Some(whose) = whose {
            self.saves.went(whose, at);
        }
    }

    /// The versions of a project that was let go from the repository it had
    /// come back to it.
    pub(crate) fn versions_came_back(&mut self, at: &str) {
        if let Some(whose) = self.whose_versions() {
            self.saves.came_back(&whose, at);
        }
    }
}

/// The versions that are kept on this computer.
pub(crate) fn keeper() -> Keeper {
    let (drawer, limits) = store::drawer();
    Keeper::new(Saves::new(drawer, limits))
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use protobench_project::{Kind, Project};
    use protobench_publish::{Drawer, Memory, Put};

    use super::*;

    /// A bench on which time passes.
    struct World {
        keeper: Keeper,
        opened: Opened,
        source: (u64, Option<String>),
        whose: Option<Whose>,
        now: f64,
    }

    /// A drawer that nothing goes in while it is shut.
    #[derive(Debug, Default)]
    struct Shut(Memory, Rc<Cell<bool>>);

    impl Drawer for Shut {
        fn names(&self) -> Vec<String> {
            self.0.names()
        }

        fn read(&self, name: &str) -> Option<String> {
            self.0.read(name)
        }

        fn write(&mut self, name: &str, text: &str) -> Put {
            if self.1.get() {
                return Put::Refused;
            }
            self.0.write(name, text)
        }

        fn remove(&mut self, name: &str) {
            self.0.remove(name);
        }
    }

    impl World {
        fn new() -> Self {
            let (_, limits) = store::drawer();
            let opened = Opened::blink().unwrap();
            Self {
                keeper: Keeper::new(Saves::new(Box::new(Memory::default()), limits)),
                whose: Some(Whose::Bench(opened.project.name.clone())),
                opened,
                source: (0, None),
                now: 0.0,
            }
        }

        fn pass(&mut self, seconds: f64) {
            let until = self.now + seconds;
            while self.now < until {
                self.now += 0.5;
                // The window opened on a day of 2026.
                let clock = 1_798_600_000 + Duration::from_secs_f64(self.now).as_secs();
                let (whose, source) = (self.whose.clone(), self.source.clone());
                let source = (source.0, || source.1);
                self.keeper
                    .frame(self.now, clock, whose, &self.opened, source);
            }
        }

        fn resistor(&mut self, ohms: u32) {
            self.opened.project.parts[0].kind = Kind::ours("resistor").with("ohms", ohms.into());
        }

        fn write(&mut self, text: Option<&str>) {
            self.source = (self.source.0 + 1, text.map(str::to_owned));
        }

        fn turn_to(&mut self, project: Project) {
            self.keeper.turn();
            self.whose = Some(Whose::Bench(project.name.clone()));
            let program = Opened::program_called(&project.firmware).unwrap();
            self.opened = Opened { project, program };
        }

        /// The resistors of the versions under a key, the newest first.
        fn kept(&self, key: &str) -> Vec<Kind> {
            let versions = self.keeper.saves.versions(key).versions;
            let open = |id: &str| self.keeper.saves.open(key, id).unwrap();
            let first = |work: Fetched| work.project.parts[0].kind;
            versions.iter().map(|one| first(open(&one.id))).collect()
        }
    }

    const BLINK: &str = "bench:Blink with a button";

    fn ohms<const N: usize>(all: [u32; N]) -> [Kind; N] {
        all.map(|ohms| Kind::ours("resistor").with("ohms", ohms.into()))
    }

    #[test]
    fn a_version_is_kept_once_the_bench_is_still() {
        let mut world = World::new();
        // An example as it comes is nobody's work.
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([]));
        world.resistor(330);
        world.pass(QUIET - 5.0);
        assert!(world.keeper.is_waiting());
        assert_eq!(world.kept(BLINK), ohms([]));
        world.pass(10.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
        // Nothing changes, and nothing more is kept.
        assert!(!world.keeper.is_waiting());
        world.pass(LONGEST * 2.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
        // What was changed and put back is no version.
        world.resistor(470);
        world.pass(5.0);
        world.resistor(330);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
    }

    #[test]
    fn a_hand_that_does_not_stop_still_leaves_versions() {
        let mut world = World::new();
        for n in 0..30 {
            world.resistor(1_000 + n);
            world.pass(5.0);
        }
        assert_eq!(world.kept(BLINK).len(), 1);
    }

    #[test]
    fn how_a_knob_was_left_makes_no_version() {
        let mut world = World::new();
        world.opened.project.parts[1].kind = Kind::ours("switch").with("closed", 0.0);
        world.pass(QUIET + 5.0);
        world.opened.project.parts[1].kind = Kind::ours("switch").with("closed", 1.0);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK).len(), 1);
    }

    #[test]
    fn what_leaves_the_bench_is_kept_as_it_leaves() {
        let mut world = World::new();
        world.pass(1.0);
        world.resistor(330);
        world.pass(1.0);
        world.turn_to(Project::empty("Lamp", crate::code::START));
        world.pass(1.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
    }

    #[test]
    fn what_could_not_be_kept_is_tried_again_as_it_leaves() {
        let mut world = World::new();
        let (_, limits) = store::drawer();
        let is_shut = Rc::new(Cell::new(true));
        let drawer = Shut(Memory::default(), is_shut.clone());
        world.keeper = Keeper::new(Saves::new(Box::new(drawer), limits));
        world.resistor(330);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([]));
        assert!(!world.keeper.is_waiting());
        is_shut.set(false);
        world.turn_to(Project::empty("Lamp", crate::code::START));
        world.pass(1.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
    }

    #[test]
    fn a_comment_in_the_program_is_a_version_too() {
        let mut world = World::new();
        world.resistor(330);
        world.write(Some("// One."));
        world.pass(5.0);
        world.write(Some("// Two."));
        world.pass(QUIET + 5.0);
        let source = |world: &World| {
            let versions = world.keeper.saves.versions(BLINK).versions;
            let newest = world.keeper.saves.open(BLINK, &versions[0].id);
            newest.unwrap().source
        };
        assert_eq!(world.kept(BLINK).len(), 1);
        assert_eq!(source(&world).as_deref(), Some("// Two."));
        world.write(Some("// Three."));
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK).len(), 2);
        assert_eq!(source(&world).as_deref(), Some("// Three."));
        // One that is not known any more is no change.
        world.write(None);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK).len(), 2);
    }

    #[test]
    fn another_project_of_the_same_name_has_versions_of_its_own() {
        let mut world = World::new();
        let example = world.opened.project.clone();
        world.resistor(330);
        world.pass(QUIET + 5.0);
        // The example again, from the start.
        world.turn_to(example);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([330]));
        world.resistor(470);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([470]));
        // The others were not thrown away.
        let aside = format!("{BLINK} (");
        let last = 1_798_600_000 + 20;
        assert_eq!(world.kept(&format!("{aside}{last}, 0)")), ohms([330]));
    }

    #[test]
    fn what_undo_brings_back_goes_on_with_its_versions() {
        let mut world = World::new();
        world.resistor(330);
        world.pass(QUIET + 5.0);
        let before = world.opened.clone();
        world.turn_to(Project::empty(&before.project.name, crate::code::START));
        world.pass(QUIET + 5.0);
        world.opened = before;
        world.pass(1.0);
        world.resistor(470);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([470, 330]));
    }

    #[test]
    fn the_versions_follow_the_project_to_its_new_name() {
        let mut world = World::new();
        world.resistor(330);
        world.pass(QUIET + 5.0);
        world.opened.project.name = "Lamp".to_owned();
        world.whose = Some(Whose::Bench("Lamp".to_owned()));
        world.keeper.renamed(world.whose.clone());
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([]));
        // The name is news too.
        assert_eq!(world.kept("bench:Lamp"), ohms([330, 330]));

        // Renamed before it had any, it takes those of nobody.
        world.turn_to(Project::empty("Untitled", crate::code::START));
        world.pass(1.0);
        world.whose = Some(Whose::Bench("Lamp".to_owned()));
        world.opened = Opened::blink().unwrap();
        world.opened.project.name = "Lamp".to_owned();
        world.keeper.renamed(world.whose.clone());
        world.resistor(680);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept("bench:Lamp"), ohms([680]));
    }

    #[test]
    fn a_project_that_goes_to_github_leaves_its_versions_under_its_address() {
        let mut world = World::new();
        world.resistor(330);
        world.pass(QUIET + 5.0);
        let whose = world.whose.take().unwrap();
        world.keeper.went(&whose, "Ada/Blink");
        world.resistor(470);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([]));
        assert_eq!(world.kept("at:ada/blink"), ohms([330]));

        // The repository gets another name.
        world.keeper.moved("ada/blink", "ada/Lamp");
        assert_eq!(world.kept("at:ada/blink"), ohms([]));
        assert_eq!(world.kept("at:ada/lamp"), ohms([330]));

        // Let go from there, it goes on with them, and not with those of
        // another that had its name meanwhile.
        let mut other = Opened::blink().unwrap();
        std::mem::swap(&mut other, &mut world.opened);
        world.whose = Some(whose.clone());
        world.resistor(680);
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([680]));
        world.whose = None;
        world.pass(1.0);
        world.keeper.came_back(&whose, "ada/lamp");
        world.whose = Some(whose);
        world.opened = other;
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept(BLINK), ohms([470, 330]));
    }

    #[test]
    fn the_file_of_a_person_is_kept_whatever_is_in_it() {
        let mut world = World::new();
        world.whose = Some(Whose::File("/home/ada/lamp.json".to_owned()));
        world.pass(QUIET + 5.0);
        assert_eq!(world.kept("file:/home/ada/lamp.json").len(), 1);
        assert_eq!(world.kept(BLINK), ohms([]));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_window_keeps_the_versions_of_what_is_built_in_it() {
        let size = egui::vec2(1_360.0, 860.0);
        let mut harness = crate::app::tests::window(size, egui::Theme::Dark);
        harness.run_steps(2);
        let later = |app: &mut App| {
            app.now += QUIET + 1.0;
            app.keep_versions(&egui::Context::default());
        };
        let app = harness.state_mut();
        let name = app.sim.opened.project.name.clone();
        let key = |name: &str| format!("bench:{name}");
        let many = |app: &App, name: &str| app.saves.saves.versions(&key(name)).versions.len();
        app.change(|project| project.parts[0].kind = Kind::ours("resistor").with("ohms", 330.0));
        app.keep_versions(&egui::Context::default());
        later(app);
        assert_eq!(many(app, &name), 1);
        // It goes on under another name, and ends when another comes.
        app.rename("Lamp");
        assert_eq!((many(app, &name), many(app, "Lamp")), (0, 1));
        app.change(|project| project.parts[0].kind = Kind::ours("resistor").with("ohms", 470.0));
        // It leaves before a frame sees the change.
        app.turn_to(Project::empty("Lamp", crate::code::START));
        app.keep_versions(&egui::Context::default());
        assert_eq!(many(app, "Lamp"), 2);
        app.change(|project| {
            let legs = project.loose(2);
            project.add_part(Kind::ours("button"), legs);
        });
        app.keep_versions(&egui::Context::default());
        later(app);
        assert_eq!(many(app, "Lamp"), 1);
    }
}

//! The bench, running at the pace of the window.

mod again;
mod travel;

pub(crate) use again::{Again, Went};

use std::collections::VecDeque;
use std::iter;

use protobench_contracts::{Span, Time};
use protobench_core::{BenchError, ProbeId};
use protobench_project::{
    Along, Answer, Built, Did, Facts, Finding, Harm, Keys, Kind, OnAir, Paths, Record, Severity,
    Shows, Terminal, Wish, findings, why,
};
use protobench_scenario::{Act, Play, Recorder, Stage, View};
use protobench_view::{Dots, Glow, Scene};
use web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
use crate::signal::Count;
use crate::{Opened, debug::Debugger, monitor::Heard, signal::Trace, sound::Voice};

/// How much of a frame the simulator may take, in seconds.
const BUDGET: f64 = 0.011;
/// The longest frame it makes up for, in seconds: after a longer one it goes
/// on from where it was.
const LONGEST: f64 = 0.1;
/// The most it still owes after a frame, in seconds: what it could not do in
/// time is done in the frames after, and what is more than this is lost. Twice
/// as slow as a common computer, one note of a tune drawn on a display takes
/// more than a tenth of a second to pay.
const OWES: f64 = 0.2;
/// Longer than this between two frames, once, the window was not being drawn,
/// and that says nothing of how fast this computer is. Again right after, it
/// is this slow.
const PAUSE: f64 = 0.5;
/// The bench advances, and is measured, this much at a time.
const STEP: Span = Span::from_ms(1);
/// How many steps go by between two looks for what is wrong with the circuit,
/// while a scenario goes: as many as with no window.
const LOOK: u64 = 20;
/// How many steps are remembered for the scope.
const MEMORY: usize = 3_000;
/// Between two of the dots that show current moving, in millimeters.
pub(crate) const GAP: f32 = 6.0;
/// Less current than this is not shown moving, in amperes.
pub(crate) const STILL: f64 = 1e-5;
/// Average current at which an LED looks fully lit, in amperes.
const FULL: f64 = 0.013;

/// How many pictures a meter looks back over: about a quarter of a second,
/// which is as often as the number on a multimeter changes.
const SETTLE: usize = 16;

/// What had gone through the parts at an instant: the charge through each
/// way of each, where it is counted, and the voltage across it added up.
struct Counted {
    at: Time,
    parts: Vec<(Vec<Option<f64>>, f64)>,
}

/// What is said of a project whose program is not one that is here.
pub(crate) fn no_program(name: &str) -> String {
    let said = crate::text::tr(
        "the program of this project is not here:",
        "o programa deste projeto não está aqui:",
    );
    format!("{said} {name}")
}

/// A point of the circuit an instrument is on, and what it did.
#[derive(Debug)]
pub(crate) struct Channel {
    pub(crate) at: Terminal,
    /// `None` where there is nothing to watch: a hole nothing is plugged in.
    probe: Option<ProbeId>,
    pub(crate) trace: Trace,
    /// Counts all it does, for who asked for that.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) count: Option<Count>,
}

impl Channel {
    /// Counts what it does from now on, and keeps its edges for a bus.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn counts(&mut self, keeps: bool) {
        self.count = Some(Count::new(keeps));
    }

    /// Whether there is something at that point.
    pub(crate) fn is_wired(&self) -> bool {
        self.probe.is_some()
    }
}

// Each is so or not by itself, and none says anything of another.
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct Sim {
    pub(crate) opened: Opened,
    pub(crate) built: Built,
    /// How often another bench took the place of the first one: a probe on one
    /// is on no other.
    pub(crate) epoch: u64,
    pub(crate) scene: Scene,
    pub(crate) running: bool,
    /// Simulated seconds in a real one: what was asked for.
    pub(crate) speed: f64,
    /// And what it reaches, when this computer does not keep up with that:
    /// steady enough to be read.
    pub(crate) reached: Option<f64>,
    /// The simulated and the real seconds of the last frames, and how many of
    /// them fell behind, all evened out; and the speed they were counted at.
    went: f64,
    took: f64,
    late: f64,
    paced: f64,
    /// Whether the last frame came after a pause.
    paused: bool,
    /// How long a frame may take to simulate, in real seconds: a frame that
    /// needs more goes as far as it got.
    pub(crate) budget: f64,
    /// Why it stopped, when it cannot go on.
    pub(crate) error: Option<String>,
    /// How bright each lamp of the scene looks.
    pub(crate) lamps: Vec<f32>,
    /// Which buttons of the scene are held down.
    pub(crate) pressed: Vec<bool>,
    /// What joins what, for a person to follow.
    pub(crate) paths: Paths,
    /// The current along each stretch of them, in amperes, smoothed for the eye.
    pub(crate) flow: Vec<f64>,
    /// How far the current has moved along each, in millimeters.
    pub(crate) moved: Vec<f32>,
    /// What the run told of the circuit up to now.
    record: Record,
    /// Whether a part that took all it could stops working.
    lets_burn: bool,
    /// What is wrong with it, and what was known when that was looked for.
    findings: Vec<Finding>,
    facts: Facts,
    /// What everything did since this was last emptied.
    pub(crate) did: Did,
    /// The current through each part, in milliamperes, step by step.
    pub(crate) traces: Vec<VecDeque<f32>>,
    /// What a meter on each part reads: the current of each way through it
    /// and the voltage across it.
    read: Vec<(Vec<f64>, f64)>,
    /// What had gone through by the end of each of the last pictures.
    counted: VecDeque<Counted>,
    /// Which button of the scene each part is: for a keypad, its first key.
    button_of: Vec<Option<usize>>,
    /// The key a finger is on, of a keypad that is held down.
    pub(crate) key: usize,
    /// Simulated time owed to the screen, in seconds.
    owed: f64,
    /// Time that went by in less than a step, since a step was last noted.
    fine: f64,
    /// What was typed to the board before its program turned the receiver
    /// on: it goes when that listens, as a person waits for a board to start.
    unsent: Vec<u8>,
    /// What the board said on its serial port, and what was typed to it.
    pub(crate) heard: Heard,
    /// The points being watched, move by move.
    pub(crate) channels: Vec<Channel>,
    /// Whether what they do is kept: not while someone looks at what was.
    pub(crate) keeping: bool,
    /// Where the program stops, and the way back to its source.
    pub(crate) debug: Debugger,
    /// What it takes to go back to an instant of the run.
    travel: travel::Travel,
    /// The scenario it goes through, if one was put on it as it was turned on.
    /// It does what a person would, and stands still where that ends.
    pub(crate) play: Option<Play>,
    /// Takes note of what a person does on it, when that was asked for as it
    /// was turned on.
    pub(crate) recorder: Option<Recorder>,
}

/// How fast current is shown moving, in millimeters a second. Real charge
/// creeps and its push is almost as fast as light: neither can be watched. More
/// current is faster, less is slower, down to a crawl: a capacitor starts with a
/// rush and ends drop by drop. By the square root, so that a hundredth of the
/// current is a tenth of the pace and both can be seen.
fn pace(current: f64) -> f32 {
    if current.abs() < STILL {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let pace = (28.0 * (current.abs() / 0.01).sqrt()).min(110.0) as f32;
    if current < 0.0 { -pace } else { pace }
}

impl Sim {
    pub(crate) fn new(opened: Opened) -> Result<Self, String> {
        let built = opened.build()?;
        Ok(Self::on(built, opened))
    }

    /// The bench of a window, which also shows a project with parts of a
    /// library that is not here: it stands still until they come.
    pub(crate) fn to_see(opened: Opened) -> Result<Self, String> {
        let built = opened.build_to_see()?;
        Ok(Self::on(built, opened))
    }

    /// Whether it waits for parts nothing is known of. Without them it is
    /// another circuit, and nothing goes on on it.
    pub(crate) fn waits(&self) -> bool {
        !self.opened.project.is_whole()
    }

    fn on(mut built: Built, opened: Opened) -> Self {
        built.write_down(&opened.project);
        let scene = Scene::new(&opened.project);
        let mut buttons = 0;
        let button_of = opened.project.parts.iter().map(|part| {
            let package = part.kind.package();
            let count = if package.keys.is_empty() {
                usize::from(package.presses.is_some())
            } else {
                Keys::COUNT
            };
            (count > 0).then(|| {
                buttons += count;
                buttons - count
            })
        });
        let button_of = button_of.collect();
        let paths = Paths::new(&opened.project);
        let links = paths.links().len();
        let parts = 0..opened.project.parts.len();
        let read = parts.map(|n| (built.currents(n), built.voltage(n)));
        let record = Record::default();
        let facts = record.facts();
        let mut sim = Self {
            read: read.collect(),
            counted: VecDeque::new(),
            paths,
            flow: vec![0.0; links],
            moved: vec![0.0; links],
            lamps: vec![0.0; scene.lamps.len()],
            pressed: vec![false; scene.buttons],
            findings: findings(&opened.project, Some(&facts)),
            record,
            lets_burn: false,
            facts,
            did: Did::default(),
            traces: vec![VecDeque::new(); opened.project.parts.len()],
            running: true,
            speed: 1.0,
            reached: None,
            went: 0.0,
            took: 0.0,
            late: 0.0,
            paced: 1.0,
            paused: false,
            // A test is told the same by a slow computer and by a fast one:
            // it gives a frame the time of a window only when it asks to.
            budget: if cfg!(test) { f64::INFINITY } else { BUDGET },
            error: None,
            button_of,
            key: 0,
            owed: 0.0,
            fine: 0.0,
            unsent: Vec::new(),
            heard: Heard::default(),
            channels: Vec::new(),
            keeping: true,
            debug: Debugger::default(),
            travel: travel::Travel::default(),
            play: None,
            recorder: None,
            opened,
            built,
            epoch: 0,
            scene,
        };
        sim.counted.push_back(sim.count());
        sim
    }

    /// Back to power-on, keeping the pace.
    pub(crate) fn restart(&mut self) {
        if let Err(error) = self.open(self.opened.clone()) {
            self.error = Some(error);
        }
    }

    /// Puts a project on the bench with its program, and turns it on, keeping
    /// the pace. One that cannot be built changes nothing, and one where only
    /// names and locks are others goes on from where it is.
    pub(crate) fn open(&mut self, opened: Opened) -> Result<(), String> {
        let was = &self.opened;
        if opened != *was && opened.program == was.program && opened.project.runs_as(&was.project) {
            self.opened = opened;
            return Ok(());
        }
        // A generator that is turned plays something else from now on, as one
        // on a table does.
        if opened != *was
            && opened.program == was.program
            && let Some(tuned) = opened.project.tuned(&was.project)
        {
            for n in tuned {
                self.built.set_generator(n, &opened.project.generators[n]);
            }
            self.opened = opened;
            return Ok(());
        }
        // So does the server of the network around it.
        if opened != *was
            && opened.program == was.program
            && let Some(pages) = opened.project.served_anew(&was.project)
        {
            for page in pages {
                self.on_air(OnAir::Serve(page));
            }
            self.opened = opened;
            return Ok(());
        }
        let mut fresh = Self::to_see(opened)?;
        fresh.lets_burn = self.lets_burn;
        for (part, by) in self.burnt_in(&fresh.opened) {
            fresh.burn(part, Some(by));
        }
        fresh.check();
        let (running, speed, budget) = (self.running, self.speed, self.budget);
        let watched: Vec<Terminal> = self.channels.iter().map(|c| c.at).collect();
        // What was asked of a program is asked of it again, and of no other.
        let same = fresh.opened.program == self.opened.program;
        let debug = std::mem::take(&mut self.debug);
        let remembers = self.remembers();
        *self = Self {
            running,
            speed,
            budget,
            debug: debug.kept(same),
            epoch: self.epoch + 1,
            ..fresh
        };
        self.watch(&watched);
        self.arm();
        self.remember(remembers);
        Ok(())
    }

    /// The parts that burned and are in that project too, by their place in it,
    /// and what burned them. Starting over mends nothing, nor does moving a
    /// wire. Where the circuit and the program are both others, so are the
    /// parts.
    fn burnt_in(&self, opened: &Opened) -> Vec<(usize, f64)> {
        let was = &self.opened;
        if opened.program != was.program && opened.project != was.project {
            return Vec::new();
        }
        let parts = was.project.parts.iter().enumerate();
        let burnt = parts.filter_map(|(part, was)| Some((was, self.built.burnt_by(part)?)));
        burnt
            .filter_map(|(was, by)| {
                let mut now = opened.project.parts.iter();
                let now = now.position(|now| now.id == was.id && now.kind == was.kind)?;
                Some((now, by))
            })
            .collect()
    }

    /// Watches these points from now on, and no other. One that was watched
    /// already keeps what it did.
    pub(crate) fn watch(&mut self, points: &[Terminal]) {
        let mut before = std::mem::take(&mut self.channels);
        for &at in points {
            let known = before.iter().position(|channel| channel.at == at);
            let channel = match known {
                Some(known) => before.swap_remove(known),
                None => Channel {
                    at,
                    probe: self.built.watch(at),
                    trace: Trace::default(),
                    #[cfg(not(target_arch = "wasm32"))]
                    count: None,
                },
            };
            self.channels.push(channel);
        }
        for gone in before.into_iter().filter_map(|channel| channel.probe) {
            self.built.bench.unwatch(gone);
        }
        self.collect();
    }

    /// Takes in what the watched points did since this was last done.
    fn collect(&mut self) {
        let now = self.built.bench.now();
        for channel in &mut self.channels {
            if let Some(probe) = channel.probe {
                let seen = self.built.bench.seen(probe);
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(count) = &mut channel.count {
                    count.take(&seen, now);
                }
                channel.trace.take(&seen, now, self.keeping);
            }
        }
    }

    /// Sets a switch or a light sensor with everything running. Answers whether
    /// it looks another way now.
    pub(crate) fn set(&mut self, part: usize, kind: Kind) -> bool {
        if let Err(error) = self.built.set(part, kind) {
            self.error = Some(error.to_string());
            return false;
        }
        let was = std::mem::replace(&mut self.opened.project.parts[part].kind, kind);
        self.did_by_hand(|| Act::Set { part, kind });
        // The lever of a switch moves.
        let is_other = !kind.looks_like(was);
        if is_other {
            self.scene = Scene::new(&self.opened.project);
        }
        is_other
    }

    /// What is wrong with the circuit, the worst first.
    pub(crate) fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// What the run told of the circuit up to now.
    pub(crate) fn facts(&self) -> &Facts {
        &self.facts
    }

    /// What would break something on a real table: the first of what is wrong.
    pub(crate) fn dangers(&self) -> impl Iterator<Item = &Finding> {
        let all = self.findings.iter();
        all.take_while(|finding| finding.severity == Severity::Breaks)
    }

    /// The first of that, if anything.
    pub(crate) fn danger(&self) -> Option<&Finding> {
        self.dangers().next()
    }

    /// Whether a part took more than it takes, or than the board gives, in the
    /// last moments.
    pub(crate) fn burns(&self, part: usize) -> bool {
        self.record.burns(part)
    }

    /// What is hot for taking too much, or burned. Nothing, where all is well.
    pub(crate) fn harms(&self) -> Vec<Harm> {
        self.built.harms()
    }

    /// Whether a part that takes all it can stops working from then on. When
    /// they no longer burn, those that did work again.
    pub(crate) fn let_burn(&mut self, lets: bool) {
        if self.lets_burn && !lets {
            for part in 0..self.opened.project.parts.len() {
                if self.built.is_burnt(part) {
                    self.replace(part);
                }
            }
        }
        self.lets_burn = lets;
    }

    /// Burns a part: nothing goes through it until it is replaced. It is for
    /// what went through it, or for what burned it before.
    fn burn(&mut self, part: usize, before: Option<f64>) {
        let burned = match before {
            Some(by) => self.built.burn_by(part, by),
            None => self.built.burn(part),
        };
        if let Err(error) = burned {
            self.error = Some(error.to_string());
        }
        self.record.note_now(&self.built);
    }

    /// Puts another in the place of a part that burned.
    pub(crate) fn replace(&mut self, part: usize) {
        if let Err(error) = self.built.replace(part) {
            self.error = Some(error.to_string());
        }
        // It is told at once, and not when it runs again.
        self.record.note_now(&self.built);
        self.check();
    }

    /// Why a part does not do what was expected of it, from what the run told
    /// up to now.
    pub(crate) fn why(&self, wish: Wish) -> Option<Answer> {
        why(&self.opened.project, &self.built, &self.record, wish)
    }

    /// Looks again for what is wrong, when the run told something new. A
    /// scenario looks by the time of the bench, and not by the frames.
    fn check(&mut self) {
        self.goes_on();
        if self.play.is_none() && self.record.facts() != self.facts {
            self.find();
        }
    }

    /// Looks again for what is wrong.
    fn find(&mut self) {
        self.travel.told(&self.record, self.built.bench.now());
        self.facts = self.record.facts();
        self.findings = findings(&self.opened.project, Some(&self.facts));
        let dangers = self.findings.iter();
        let dangers = dangers.filter(|finding| finding.severity == Severity::Breaks);
        self.travel.mark(dangers, self.built.bench.now());
    }

    pub(crate) fn seconds(&self) -> f64 {
        (self.built.bench.now() - Time::ZERO).as_secs_f64()
    }

    pub(crate) fn is_button(&self, part: usize) -> bool {
        self.button_of.get(part).is_some_and(Option::is_some)
    }

    /// Whether it is held down: of a keypad, any of its keys.
    pub(crate) fn is_held(&self, part: usize) -> bool {
        let first = self.button_of.get(part).copied().flatten();
        let count = if self.is_keypad(part) { Keys::COUNT } else { 1 };
        first.is_some_and(|first| self.pressed[first..first + count].contains(&true))
    }

    /// Whether it has keys, each held by itself.
    pub(crate) fn is_keypad(&self, part: usize) -> bool {
        let parts = &self.opened.project.parts;
        parts
            .get(part)
            .is_some_and(|p| !p.kind.package().keys.is_empty())
    }

    /// Holds down one part, or none: of a keypad, the key the finger is on.
    pub(crate) fn hold(&mut self, held: Option<usize>) {
        if held.is_none() && !self.running && self.is_back() {
            // What was held at that instant is held in it, by nobody now.
            return;
        }
        for part in 0..self.button_of.len() {
            let Some(first) = self.button_of[part] else {
                continue;
            };
            let is_keypad = self.is_keypad(part);
            let count = if is_keypad { Keys::COUNT } else { 1 };
            for key in 0..count {
                let down = held == Some(part) && (!is_keypad || key == self.key);
                if self.pressed[first + key] == down {
                    continue;
                }
                self.pressed[first + key] = down;
                let done = if is_keypad {
                    self.built.press_key(part, key, down)
                } else {
                    self.built.press(part, down)
                };
                if let Err(error) = done {
                    self.error = Some(error.to_string());
                }
                let key = is_keypad.then_some(key);
                self.did_by_hand(|| Act::Hold { part, key, down });
            }
        }
    }

    /// Takes note of something a person did, while that is wanted.
    fn did_by_hand(&mut self, act: impl FnOnce() -> Act) {
        // From an earlier instant it is another run, that nobody took note of.
        self.goes_on();
        let ms = self.steps();
        if let Some(recorder) = &mut self.recorder {
            recorder.note(ms, act());
        }
    }

    /// How many whole steps went by since it was turned on.
    pub(crate) fn steps(&self) -> u64 {
        (self.built.bench.now() - Time::ZERO).as_ps() / STEP.as_ps()
    }

    /// Presses or lets go of one key of a keypad, whatever the others do.
    pub(crate) fn press_key(&mut self, part: usize, key: usize, down: bool) {
        let first = self.button_of.get(part).copied().flatten();
        let Some(first) = first.filter(|_| self.is_keypad(part) && key < Keys::COUNT) else {
            return;
        };
        self.pressed[first + key] = down;
        if let Err(error) = self.built.press_key(part, key, down) {
            self.error = Some(error.to_string());
        }
    }

    /// Presses or lets go of one button, whatever the others do.
    pub(crate) fn press(&mut self, part: usize, down: bool) {
        let Some(button) = self.button_of.get(part).copied().flatten() else {
            return;
        };
        self.pressed[button] = down;
        if let Err(error) = self.built.press(part, down) {
            self.error = Some(error.to_string());
        }
    }

    /// Advances by a frame that took `seconds`. Faster than this computer
    /// goes, it goes as far as it gets, and the pace it reached is told.
    pub(crate) fn frame(&mut self, seconds: f64) {
        if !self.running || self.error.is_some() || self.waits() {
            // Stopped, it owes nothing: it goes on from here.
            self.owed = 0.0;
            return;
        }
        // The most it makes up for, at the speed it goes at now.
        let most = OWES * self.speed;
        // After a hiccup it goes on from here, rather than rushing to catch up.
        self.owed = self.owed.min(most) + seconds.min(LONGEST) * self.speed;
        let wanted = self.owed;
        let started = Instant::now();
        let before = self.charges();
        let passed = self.passed();
        let mut done = 0.0;
        while self.owed >= STEP.as_secs_f64() && self.error.is_none() && self.running {
            self.step(STEP);
            self.owed -= STEP.as_secs_f64();
            done += STEP.as_secs_f64();
            if started.elapsed().as_secs_f64() > self.budget {
                break;
            }
        }
        if !self.running {
            // It stopped where it was asked to: the rest is not owed.
            self.owed = 0.0;
        }
        if self.speed < 1.0 && done == 0.0 && self.owed > 0.0 && self.play.is_none() {
            // Slower than a step a frame: go by what there is. A scenario
            // goes by whole steps, whatever the pace.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let span = Span::from_ps((self.owed * 1e12) as u64);
            self.advance(span);
            done = self.owed;
            self.owed = 0.0;
            // The scope and what is watched for go by whole steps.
            self.fine += done;
            if self.fine >= STEP.as_secs_f64() {
                self.fine -= STEP.as_secs_f64();
                self.note();
            }
        }
        // A program works in bursts: a frame with a whole picture for a display
        // in it can take longer than it has, and the ones after it have time
        // to spare. So what was not done is done in those, and only what is
        // more than they make up for is lost.
        let mut behind = self.owed > most;
        self.owed = self.owed.min(most);
        // Of a frame that took longer than it makes up for, the rest is lost.
        behind |= seconds > LONGEST;
        let paused = std::mem::replace(&mut self.paused, seconds > PAUSE);
        if wanted > 0.0 && (paused || !self.paused) {
            self.paces(done, seconds, behind);
        }
        self.look(&before, done);
        self.follow(&passed, done, seconds);
        self.meter();
        self.listen();
        self.check();
    }

    /// Takes note of a frame: the time it simulated, the time it took, and
    /// whether it fell behind. One slow frame is a hiccup, and a pace that
    /// changes at every frame cannot be read: they are evened out over a few
    /// of them, and it takes more than half of those behind to say that this
    /// computer does not keep up, and nearly none to say that it does again.
    ///
    /// The two times are evened out each by itself. The average of what every
    /// frame reached would count a short one as much as a long one, and say
    /// more than what goes by on the clock.
    fn paces(&mut self, done: f64, seconds: f64, behind: bool) {
        if (self.paced - self.speed).abs() > f64::EPSILON || self.took <= 0.0 {
            // Another speed was asked for: what was true of the last is not
            // of this one.
            (self.paced, self.late) = (self.speed, 0.0);
            (self.went, self.took) = (seconds * self.speed, seconds.max(1e-3));
            self.reached = None;
        }
        self.went = self.went * 0.9 + done * 0.1;
        self.took = self.took * 0.9 + seconds * 0.1;
        self.late = self.late * 0.9 + if behind { 0.1 } else { 0.0 };
        if self.late > 0.5 || self.reached.is_some() && self.late >= 0.1 {
            self.reached = Some(self.went / self.took);
        } else if self.late < 0.1 {
            self.reached = None;
        }
    }

    /// Runs for a while, however long it takes: for a picture with no window.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run_for(&mut self, span: Span) {
        let (before, from) = (self.charges(), self.seconds());
        let passed = self.passed();
        // A meter reads the whole of this run, and nothing of before it.
        self.counted.clear();
        self.counted.push_back(self.count());
        let mut left = span.as_ps();
        while left > 0 && self.error.is_none() && self.debug.why.is_none() && !self.waits() {
            let step = left.min(STEP.as_ps());
            self.step(Span::from_ps(step));
            left -= step;
        }
        // Less than was asked, when the program stopped before.
        let done = self.seconds() - from;
        self.look(&before, done);
        self.follow(&passed, done, 1.0);
        self.meter();
        self.listen();
        self.check();
    }

    /// Takes in what the board said on its serial port since the last look.
    fn listen(&mut self) {
        let now = self.built.bench.now().as_ps();
        self.heard.hear_at(now, &self.built.serial.take());
    }

    /// Types a line to the board on its serial port, and ends it as a
    /// terminal does: with a line feed.
    pub(crate) fn type_line(&mut self, line: &str) {
        self.unsent.extend_from_slice(line.as_bytes());
        self.unsent.push(b'\n');
        self.send_typed();
        self.heard.typed_at(self.built.bench.now().as_ps(), line);
        self.did_by_hand(|| Act::Type(line.to_owned()));
    }

    /// Does something on the network around the board. What is opened has a
    /// number.
    pub(crate) fn on_air(&mut self, what: OnAir) -> Option<u64> {
        let number = self.built.set_on_air(what);
        self.goes_on();
        number
    }

    /// Sends what was typed, once the board listens.
    fn send_typed(&mut self) {
        if !self.unsent.is_empty() && self.built.serial.framing().listens {
            let bytes = std::mem::take(&mut self.unsent);
            self.built.type_in(&bytes);
        }
    }

    /// What went through every branch of every part since the start.
    fn passed(&self) -> Vec<Option<f64>> {
        let parts = 0..self.opened.project.parts.len();
        parts.flat_map(|n| self.built.branch_charges(n)).collect()
    }

    /// The current along each stretch, and how far that moves what is drawn
    /// going along it in `seconds` of the screen.
    ///
    /// It is the average of the `simulated` seconds since `before`, not what
    /// there is at the end of them: a capacitor may fill between two pictures.
    fn follow(&mut self, before: &[Option<f64>], simulated: f64, seconds: f64) {
        if simulated <= 0.0 {
            return;
        }
        let parts = 0..self.opened.project.parts.len();
        let now: Vec<f64> = parts.flat_map(|n| self.built.currents(n)).collect();
        let passed = self.passed();
        let branches: Vec<f64> = now
            .into_iter()
            .zip(before.iter().zip(passed))
            .map(|(now, counted)| match counted {
                (Some(before), Some(after)) => (after - before) / simulated,
                _ => now,
            })
            .collect();
        // A few hundredths of a second to settle, as the eye does.
        let keep = (-seconds * 35.0).exp();
        let now = self.paths.flow(&branches);
        for ((flow, moved), now) in self.flow.iter_mut().zip(&mut self.moved).zip(now) {
            *flow = *flow * keep + now * (1.0 - keep);
            #[allow(clippy::cast_possible_truncation)]
            let step = pace(*flow) * seconds as f32;
            *moved = (*moved + step).rem_euclid(GAP);
        }
    }

    /// What has gone through the parts up to now.
    fn count(&self) -> Counted {
        let parts = 0..self.opened.project.parts.len();
        let count = |n| (self.built.branch_charges(n), self.built.volt_seconds(n));
        Counted {
            at: self.built.bench.now(),
            parts: parts.map(count).collect(),
        }
    }

    /// Reads the meters: the average since the first of the last pictures, as
    /// a multimeter does, not what there is at this instant. A pin that
    /// flickers fast, as PWM does, reads as a steady number between on and
    /// off.
    fn meter(&mut self) {
        let now = self.count();
        let Some(first) = self.counted.front() else {
            self.counted.push_back(now);
            return;
        };
        let seconds = (now.at - first.at).as_secs_f64();
        if seconds <= 0.0 {
            return;
        }
        let parts = first.parts.iter().zip(&now.parts);
        for (n, (read, (before, after))) in self.read.iter_mut().zip(parts).enumerate() {
            // What nobody counts, the base of a transistor, is as it is now.
            let counted = before
                .0
                .iter()
                .zip(&after.0)
                .map(Some)
                .chain(iter::repeat(None));
            let ways = self.built.currents(n).into_iter().zip(counted);
            read.0 = ways
                .map(|(instant, counted)| match counted {
                    Some((Some(before), Some(after))) => (after - before) / seconds,
                    _ => instant,
                })
                .collect();
            read.1 = (after.1 - before.1) / seconds;
        }
        self.counted.push_back(now);
        if self.counted.len() > SETTLE {
            self.counted.pop_front();
        }
    }

    /// The current of each way through a part, as a meter reads it, in the
    /// order of [`Kind::branches`].
    pub(crate) fn currents(&self, part: usize) -> &[f64] {
        self.read.get(part).map_or(&[], |read| &read.0)
    }

    /// What a buzzer sounds like now, if it sounds: one that beeps by itself
    /// while enough goes through it, a passive one while what it is given
    /// goes up and down often enough to be a note.
    pub(crate) fn voice(&self, part: usize) -> Option<Voice> {
        let package = self.opened.project.parts.get(part)?.kind.package();
        if package.shows.contains(&Shows::Note) {
            let tone = self.built.tone(part)?;
            let hertz = tone.hertz(self.built.bench.now())?;
            #[allow(clippy::cast_possible_truncation)]
            return Some(Voice {
                hertz: hertz as f32,
                // The coil straight on a pin swings by about 2 V.
                level: (tone.swing() / 2.0).sqrt().min(1.0) as f32,
            });
        }
        let is_loud = package.shows.contains(&Shows::Sound)
            && self.current(part).abs() > package.sounds_from()?;
        is_loud.then_some(Voice {
            hertz: Voice::BEEP,
            level: 1.0,
        })
    }

    /// Every buzzer that sounds now: none while time stands still.
    pub(crate) fn voices(&self) -> Vec<Voice> {
        if !self.running || self.error.is_some() || self.waits() {
            return Vec::new();
        }
        let parts = 0..self.opened.project.parts.len();
        parts.filter_map(|part| self.voice(part)).collect()
    }

    /// The current of a part, as a meter reads it: that of its first way, or
    /// of all its lights, or all a chip takes in.
    pub(crate) fn current(&self, part: usize) -> f64 {
        let all = self.currents(part);
        let kind = self.opened.project.parts.get(part).map(|p| p.kind);
        all.iter().take(kind.map_or(1, Kind::taking)).sum()
    }

    /// The voltage across a part, as a meter reads it.
    pub(crate) fn voltage(&self, part: usize) -> f64 {
        self.read.get(part).map_or(0.0, |read| read.1)
    }

    /// The current along a wire, from its start to its end.
    pub(crate) fn wire_current(&self, wire: usize) -> f64 {
        let mut links = self.paths.links().iter().zip(&self.flow);
        let found = links.find(|(link, _)| link.along == Along::Wire(wire));
        found.map_or(0.0, |(_, flow)| *flow)
    }

    fn step(&mut self, span: Span) {
        if let Some(mut play) = self.play.take() {
            play.go(self);
            // It stands where that ended, to be looked at.
            self.running &= !play.is_over();
            self.play = Some(play);
            return;
        }
        self.advance(span);
        self.send_typed();
        self.note();
    }

    /// Takes note of a step that went by: for the scope, and of the most that
    /// went through each part and pin. Answers what went on in it.
    fn note(&mut self) -> Did {
        self.travel.step(self.built.bench.now());
        for (part, trace) in self.traces.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            trace.push_back((self.built.current(part) * 1e3) as f32);
            if trace.len() > MEMORY {
                trace.pop_front();
            }
        }
        let did = self.built.did();
        self.record.note(&self.opened.project, &self.built, &did);
        if self.lets_burn {
            for part in self.built.lost() {
                self.burn(part, None);
            }
        }
        self.did.add(&did);
        did
    }

    fn advance(&mut self, span: Span) {
        let until = self.built.bench.now() + span;
        loop {
            match self.built.run_until(until) {
                Ok(()) => break,
                Err(BenchError::Paused) if self.halts() => break,
                // On the way to where a step ends, it goes on.
                Err(BenchError::Paused) => {}
                Err(error) => {
                    self.error = Some(error.to_string());
                    break;
                }
            }
        }
        self.collect();
    }

    /// Does something that takes a little of the time of the bench, and shows
    /// what came of it.
    pub(crate) fn show_after(&mut self, act: impl FnOnce(&mut Self)) {
        let (before, passed) = (self.charges(), self.passed());
        let from = self.seconds();
        act(self);
        self.collect();
        let done = self.seconds() - from;
        self.look(&before, done);
        self.follow(&passed, done, done);
        self.meter();
        self.listen();
        self.check();
    }

    /// What went through each lamp of the scene since the start.
    fn charges(&self) -> Vec<f64> {
        let board = self.built.bench.usage(self.built.board_led);
        let mut all = vec![0.0; self.scene.lamps.len()];
        all[0] = board.map_or(0.0, |usage| usage.charge.0);
        for (part, lamps) in self.scene.lamp_of.iter().enumerate() {
            for (lamp, charge) in lamps.iter().zip(self.built.charges(part)) {
                all[*lamp] = charge;
            }
        }
        all
    }

    /// How far each thing of the scene that turns is, in degrees.
    pub(crate) fn spins(&self) -> Vec<f32> {
        let mut all = Vec::new();
        for (part, spinner) in self.scene.spin_of.iter().enumerate() {
            let Some(spinner) = *spinner else { continue };
            let kind = self.opened.project.parts[part].kind;
            let Some(by) = kind.package().drawing.turns() else {
                continue;
            };
            let mut settings = kind.settings();
            settings.push(("angle", self.built.moves(part).angle));
            let degrees = by.with(&settings);
            all.resize(all.len().max(spinner + 1), 0.0);
            #[allow(clippy::cast_possible_truncation)]
            let degrees = degrees as f32;
            all[spinner] = degrees;
        }
        all
    }

    /// What each display of the scene shows now.
    pub(crate) fn screens(&self) -> Vec<Dots> {
        let blank = Dots {
            size: [16, 2],
            dark: [0; 100],
            is_lit: false,
        };
        let mut all = Vec::new();
        for (part, screen) in self.scene.screen_of.iter().enumerate() {
            let (Some(screen), Some(glass)) = (*screen, self.built.screen(part)) else {
                continue;
            };
            all.resize(all.len().max(screen + 1), blank);
            let mut dark = blank.dark;
            for (word, now) in dark.iter_mut().zip(glass.dots()) {
                *word = now;
            }
            all[screen] = Dots {
                size: glass.size().map(narrow),
                dark,
                is_lit: glass.is_lit(),
            };
        }
        all
    }

    /// The color of each light of the scene that the code of a part shows.
    pub(crate) fn lights(&self) -> Vec<[u8; 3]> {
        let mut all = vec![[0; 3]; self.scene.lights];
        for (part, first) in self.scene.light_of.iter().enumerate() {
            let (Some(first), Some(pixels)) = (*first, self.built.pixels(part)) else {
                continue;
            };
            for (light, color) in all[first..].iter_mut().zip(pixels.colors()) {
                *light = color;
            }
        }
        all
    }

    /// What each display of dots that shine shows now.
    pub(crate) fn panels(&self) -> Vec<Glow> {
        let dark = Glow {
            lit: [0; 256],
            size: [128, 64],
            level: 0.0,
        };
        let mut all = Vec::new();
        for (part, panel) in self.scene.panel_of.iter().enumerate() {
            let (Some(panel), Some(glass)) = (*panel, self.built.panel(part)) else {
                continue;
            };
            all.resize(all.len().max(panel + 1), dark);
            all[panel] = Glow {
                lit: glass.dots(),
                size: glass.size().map(narrow),
                level: glass.brightness(),
            };
        }
        all
    }

    /// What the eye makes of the current since `before`: an average, so a pin
    /// that flickers fast looks dimmed.
    fn look(&mut self, before: &[f64], seconds: f64) {
        if seconds <= 0.0 {
            return;
        }
        let now = self.charges();
        for ((lamp, now), before) in self.lamps.iter_mut().zip(now).zip(before) {
            let current = ((now - before) / seconds).max(0.0);
            #[allow(clippy::cast_possible_truncation)]
            let light = (current / FULL).min(1.0).powf(0.55) as f32;
            *lamp = light;
        }
        // The lights of a strip shine as they were told to, not by what
        // goes through a branch: three lamps to a light.
        for (part, lamps) in self.scene.lamp_of.iter().enumerate() {
            let Some(pixels) = self.built.pixels(part) else {
                continue;
            };
            // Its lamps are those of its branches, when it has some.
            if self.opened.project.parts[part].kind.lights() > 0 {
                continue;
            }
            let colors = pixels.colors();
            for (lamp, color) in lamps.iter().zip(colors.as_flattened()) {
                self.lamps[*lamp] = (f32::from(*color) / 255.0).powf(0.55);
            }
        }
    }
}

/// A scenario goes on it as it does with no window: the same things, in the
/// same order.
impl Stage for Sim {
    fn view(&self) -> View<'_> {
        View {
            project: &self.opened.project,
            built: &self.built,
            record: &self.record,
            findings: &self.findings,
        }
    }

    fn act(&mut self, act: &Act) -> Result<(), String> {
        match act {
            Act::Hold {
                part,
                key: Some(key),
                down,
            } => self.press_key(*part, *key, *down),
            Act::Hold { part, down, .. } => self.press(*part, *down),
            Act::Set { part, kind } => {
                self.set(*part, *kind);
                self.find();
            }
            Act::Type(line) => self.type_line(line),
        }
        self.error.clone().map_or(Ok(()), Err)
    }

    fn pass(&mut self) -> Result<(Did, Vec<u8>), String> {
        self.advance(STEP);
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.send_typed();
        let did = self.note();
        if self.steps().is_multiple_of(LOOK) && self.record.facts() != self.facts {
            self.find();
        }
        let said = self.built.serial.take();
        let now = self.built.bench.now().as_ps();
        self.heard.hear_at(now, &said);
        Ok((did, said))
    }
}

/// How many of something a display has, as the drawing takes it.
fn narrow(many: usize) -> u8 {
    u8::try_from(many).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use protobench_project::{Kind, Project, Trouble};
    use serde_json::{Value, json};

    use super::*;

    fn sim() -> Sim {
        Sim::new(Opened::blink().unwrap()).unwrap()
    }

    #[test]
    fn a_frame_moves_simulated_time_by_its_speed() {
        let mut sim = sim();
        sim.speed = 0.1;
        for _ in 0..10 {
            sim.frame(0.016);
        }
        assert!((sim.seconds() - 0.016).abs() < 0.0015, "{}", sim.seconds());
        sim.running = false;
        let stopped = sim.seconds();
        sim.frame(0.016);
        assert!((sim.seconds() - stopped).abs() < 1e-12);
    }

    #[test]
    fn faster_than_the_clock_it_goes_as_fast_as_asked_when_there_is_time() {
        for speed in [2.0, 4.0] {
            let mut sim = sim();
            sim.speed = speed;
            // Half a second of frames, each with all the time it needs.
            sim.budget = f64::INFINITY;
            for _ in 0..30 {
                sim.frame(1.0 / 60.0);
            }
            assert_eq!(sim.error, None);
            let went = sim.seconds();
            assert!((went - speed * 0.5).abs() < 0.002, "{speed}: {went}");
            assert_eq!(sim.reached, None, "{speed}");
        }
    }

    #[test]
    fn a_bench_that_does_not_keep_up_says_the_pace_it_reaches() {
        let mut sim = sim();
        sim.speed = 4.0;
        // No time at all for a frame: it does one step and has to stop.
        sim.budget = 0.0;
        for _ in 0..3 {
            sim.frame(1.0 / 60.0);
        }
        // A hiccup is not said.
        assert_eq!(sim.reached, None);
        for _ in 0..57 {
            sim.frame(1.0 / 60.0);
        }
        // A step of a millisecond in a sixtieth of a second: 0.06 of the clock.
        assert!((sim.seconds() - 0.060).abs() < 1e-9, "{}", sim.seconds());
        let reached = sim.reached.unwrap();
        assert!((0.055..0.08).contains(&reached), "{reached}");
        // It does not run to catch up with all it could not do: what it may
        // owe, and no more.
        sim.budget = f64::INFINITY;
        sim.frame(1.0 / 60.0);
        let most = 0.061 + 4.0 * (OWES + 1.0 / 60.0);
        assert!(sim.seconds() < most, "{}", sim.seconds());

        // With time again, it stops saying so; and asked for another speed,
        // what was true of the last one is not said of it.
        for _ in 0..40 {
            sim.frame(1.0 / 60.0);
        }
        assert_eq!(sim.reached, None);
        sim.budget = 0.0;
        for _ in 0..30 {
            sim.frame(1.0 / 60.0);
        }
        assert!(sim.reached.is_some());
        sim.speed = 1.0;
        sim.budget = f64::INFINITY;
        sim.frame(1.0 / 60.0);
        assert_eq!(sim.reached, None);
    }

    #[test]
    fn a_burst_of_work_costs_no_time_when_the_frames_after_it_have_some_to_spare() {
        let mut sim = sim();
        // Some frames have time for one step and no more, as around each note
        // of a tune that is drawn on a display too: two in twelve, and on a
        // slower computer ten in forty, which is more than a tenth of a second.
        let mut real = 0.0;
        for (busy, of) in [(2, 12), (10, 40)] {
            for n in 0..600 {
                sim.budget = if n % of < busy { 0.0 } else { f64::INFINITY };
                sim.frame(1.0 / 60.0);
                real += 1.0 / 60.0;
                assert_eq!(sim.reached, None, "{busy} in {of}: behind at frame {n}");
            }
            let went = sim.seconds();
            assert!((went - real).abs() < 0.002, "{busy} in {of}: {went}");
        }
        // Stopped with some of it still to do, it goes on from where it was.
        sim.budget = 0.0;
        frames(&mut sim, &[1.0 / 60.0], 3);
        sim.running = false;
        sim.frame(1.0 / 60.0);
        sim.running = true;
        sim.budget = f64::INFINITY;
        let from = sim.seconds();
        sim.frame(1.0 / 60.0);
        assert!(sim.seconds() - from < 0.018, "{}", sim.seconds() - from);
    }

    /// Frames of these lengths, one after the other, and the pace that a clock
    /// on the wall gives them.
    fn frames(sim: &mut Sim, lengths: &[f64], count: usize) -> f64 {
        let (from, mut real) = (sim.seconds(), 0.0);
        for seconds in lengths.iter().cycle().take(count) {
            sim.frame(*seconds);
            real += seconds;
        }
        (sim.seconds() - from) / real
    }

    #[test]
    fn the_pace_it_says_is_the_one_on_the_clock_however_uneven_the_frames() {
        let mut sim = sim();
        // A step a frame, some frames short and some long: three
        // milliseconds of the bench in sixty.
        sim.budget = 0.0;
        frames(&mut sim, &[0.005, 0.005, 0.050], 90);
        let clock = frames(&mut sim, &[0.005, 0.005, 0.050], 3);
        assert!((clock - 0.05).abs() < 1e-9, "{clock}");
        let mut said = 0.0;
        for _ in 0..3 {
            frames(&mut sim, &[0.005, 0.005, 0.050], 3);
            said += sim.reached.unwrap() / 3.0;
        }
        assert!((said / clock - 1.0).abs() < 0.2, "{said} for {clock}");
    }

    #[test]
    fn a_window_drawn_a_few_times_a_second_does_not_keep_up_and_says_so() {
        let mut sim = sim();
        // Four pictures a second, with time for all they ask for: it makes up
        // for a tenth of a second of each, and the rest is lost.
        sim.budget = f64::INFINITY;
        let clock = frames(&mut sim, &[0.25], 60);
        assert!((clock - 0.4).abs() < 0.01, "{clock}");
        let reached = sim.reached.unwrap();
        assert!((reached - clock).abs() < 0.02, "{reached} for {clock}");
        // Slower still, with nearly a second to each, they are no pauses.
        let clock = frames(&mut sim, &[0.8], 60);
        assert!((clock - 0.125).abs() < 0.01, "{clock}");
        let reached = sim.reached.unwrap();
        assert!((reached - clock).abs() < 0.02, "{reached} for {clock}");
        // Not looked at for a minute, it says nothing new of the pace.
        frames(&mut sim, &[1.0 / 60.0], 60);
        assert_eq!(sim.reached, None);
        sim.frame(60.0);
        frames(&mut sim, &[1.0 / 60.0], 5);
        assert_eq!(sim.reached, None);
    }

    #[test]
    fn a_note_is_the_same_however_far_behind_the_bench_is() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "melody.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        for (speed, budget) in [(1.0, f64::INFINITY), (4.0, f64::INFINITY), (4.0, 0.0)] {
            let mut sim = Sim::new(Opened {
                project: project.clone(),
                program: program.clone(),
            })
            .unwrap();
            (sim.speed, sim.budget) = (speed, budget);
            while sim.seconds() < 0.1 {
                sim.frame(1.0 / 60.0);
            }
            // The first note, an E: behind, it lasts longer, and no lower.
            let [voice] = sim.voices()[..] else {
                panic!("{:?}", sim.voices());
            };
            assert!((voice.hertz - 329.71).abs() < 0.05, "{speed}: {voice:?}");
        }
    }

    // A test runner on a pull request may have no GPU, so this waits to be
    // asked for, like the others that open a window.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_window_goes_faster_than_the_clock_and_says_so_when_it_cannot() {
        use eframe::egui;
        use egui_kittest::kittest::Queryable;

        use crate::{
            app::tests::{picture, window},
            text::tr,
        };

        let real = tr("Real pace:", "Ritmo real:");
        let speeds = tr("Speed:", "Velocidade:");
        // On a phone they are all under the one it goes at.
        let choose = |harness: &mut egui_kittest::Harness<'static, crate::app::App>, name: &str| {
            if harness.query_by_label(name).is_none() {
                harness.get_by_label_contains(speeds).click();
                harness.run_steps(3);
            }
            harness.get_by_label(name).click();
        };
        for size in [egui::vec2(1360.0, 860.0), egui::vec2(390.0, 760.0)] {
            let mut harness = window(size, egui::Theme::Dark);
            harness.run_steps(4);
            for (name, speed) in [("2×", 2.0), ("4×", 4.0)] {
                // With all the time a frame needs, it goes as fast as asked,
                // and nothing says otherwise.
                harness.state_mut().sim.budget = f64::INFINITY;
                choose(&mut harness, name);
                harness.run_steps(2);
                assert!((harness.state().sim.speed - speed).abs() < 1e-12);
                let from = harness.state().sim.seconds();
                harness.run_steps(30);
                let went = (harness.state().sim.seconds() - from) / 0.5;
                assert!((went / speed - 1.0).abs() < 0.01, "{speed}: {went}");
                assert_eq!(harness.state().sim.reached, None);
                assert!(harness.query_all_by_label_contains(real).next().is_none());

                // With none, it goes a step a frame, and that is what shows.
                harness.state_mut().sim.budget = 0.0;
                harness.run_steps(60);
                picture(&mut harness, &format!("speed-{speed}-{}.png", size.x));
                let reached = harness.state().sim.reached.unwrap();
                assert!((0.055..0.08).contains(&reached), "{reached}");
                let shown = format!("{real} {reached:.2}×");
                let shown = harness.get_by_label(&shown);
                // On a phone too, all of the bar is on the screen.
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let first = harness.get_by_label(tr("Start over", "Recomeçar"));
                let last = harness.query_by_label("4×");
                let last = last.unwrap_or_else(|| harness.get_by_label_contains(speeds));
                for part in [shown.rect(), first.rect(), last.rect()] {
                    assert!(screen.shrink(8.0).contains_rect(part), "{part:?}");
                }
            }
            // Slower than the clock, with the time a frame really has, any
            // computer keeps up.
            harness.state_mut().sim.budget = BUDGET;
            choose(&mut harness, "1/10×");
            harness.run_steps(40);
            assert_eq!(harness.state().sim.reached, None);
            assert!(harness.query_all_by_label_contains(real).next().is_none());
        }
    }

    #[test]
    fn current_is_shown_going_around_the_circuit() {
        let mut sim = sim();
        sim.run_for(Span::from_ms(100));
        // Out of D8 and back into GND, the same.
        let (out, back) = (sim.wire_current(0), -sim.wire_current(2));
        assert!(out > 0.005, "{out}");
        assert!((out - back).abs() < out * 0.05, "{out} out and {back} back");
        sim.run_for(Span::from_ms(200));
        // What is shown is the average of each run: the LED went off in that one.
        sim.run_for(Span::from_ms(20));
        assert!(sim.wire_current(0).abs() < STILL);
    }

    #[test]
    fn the_led_shines_when_current_goes_through() {
        let mut sim = sim();
        sim.run_for(Span::from_ms(100));
        assert!(sim.lamps[1] > 0.95, "{:?}", sim.lamps);
        assert!(sim.lamps[0] < 0.01, "{:?}", sim.lamps);
        sim.run_for(Span::from_ms(200));
        sim.run_for(Span::from_ms(20));
        assert!(sim.lamps[1] < 0.01, "{:?}", sim.lamps);
        sim.hold(Some(2));
        sim.run_for(Span::from_ms(5));
        sim.run_for(Span::from_ms(20));
        assert!(sim.pressed[0] && sim.lamps[0] > 0.3, "{:?}", sim.lamps);
        assert!(sim.lamps[1] > 0.95, "{:?}", sim.lamps);
    }

    #[test]
    fn a_button_from_the_supply_to_ground_is_a_short_and_burns_while_it_is_held() {
        // The button of the blink example, with the pin it was read by
        // taken off and 5 V put there instead.
        let blink = Opened::blink().unwrap();
        let mut project = blink.project.clone();
        let wire = project
            .wires
            .iter_mut()
            .find(|w| w.from.to_string() == "D2");
        wire.unwrap().from = Terminal::parse("5V").unwrap();
        let mut sim = Sim::new(Opened { project, ..blink }).unwrap();
        // It is known before anyone presses it, and before it runs.
        let shorts = |sim: &Sim| match sim.danger() {
            Some(Finding {
                trouble: Trouble::ShortsWhenClosed { most },
                parts,
                ..
            }) if *parts == [2] => *most,
            other => panic!("{other:?}"),
        };
        assert_eq!(shorts(&sim), None);
        sim.run_for(Span::from_ms(50));
        assert_eq!(shorts(&sim), None);
        assert!(!sim.burns(2));
        sim.press(2, true);
        sim.run_for(Span::from_ms(50));
        assert!(shorts(&sim).is_some_and(|most| most > 1.0));
        assert!(sim.burns(2));
    }

    #[test]
    fn what_is_typed_at_power_on_waits_for_the_board_to_listen() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "talk.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        // Before the program ran an instruction, nothing listens.
        assert!(!sim.built.serial.framing().listens);
        sim.type_line("on");
        sim.run_for(Span::from_ms(300));
        assert_eq!(sim.error, None);
        assert!(
            sim.heard.said().contains("The light is on."),
            "{}",
            sim.heard.said()
        );
    }

    #[test]
    fn the_scope_goes_on_at_a_hundredth_of_the_pace() {
        let mut sim = Sim::new(Opened::blink().unwrap()).unwrap();
        sim.speed = 0.01;
        // A second of frames is ten steps of the bench, none of them whole
        // in a frame.
        for _ in 0..60 {
            sim.frame(1.0 / 60.0);
        }
        assert_eq!(sim.error, None);
        assert!((sim.seconds() - 0.01).abs() < 1e-4, "{}", sim.seconds());
        let noted = sim.traces[0].len();
        assert!((9..=10).contains(&noted), "{noted}");
    }

    #[test]
    fn the_plotter_draws_the_knob_on_its_display_and_the_picture_gets_the_dots() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "plotter.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (knob, oled) = (place("R1"), place("OLED1"));
        // Before the program turned it on, nothing shines.
        sim.run_for(Span::from_ms(15));
        let [glass] = sim.panels()[..] else {
            panic!("one display");
        };
        assert!(glass.lit == [0; 256] && glass.level == 0.0);
        let asleep = sim.current(oled);
        assert!(asleep.abs() < 0.3e-3, "{asleep}");

        // Half of 5 V, in numbers and as a line at the middle of its rows:
        // row 63 is 0 V and row 16 is 5 V.
        sim.run_for(Span::from_ms(500));
        assert_eq!(sim.error, None);
        let panel = sim.built.panel(oled).unwrap().clone();
        assert!(panel.is_on());
        let line: Vec<usize> = (0..20)
            .map(|x| (16..64).find(|y| panel.dot(x, *y)).unwrap())
            .collect();
        assert!(line.iter().all(|y| (39..=41).contains(y)), "{line:?}");
        // "A0 2.50 V": the A has its bar, and the top band holds no more
        // than letters.
        let text: usize = (0..54)
            .map(|x| (0..8).filter(|y| panel.dot(x, *y)).count())
            .sum();
        assert!((80..160).contains(&text), "{text}");
        assert!((0..5).all(|x| panel.dot(x, 4)));
        let [glass] = sim.panels()[..] else {
            panic!("one display");
        };
        assert_eq!(glass.lit, panel.dots());
        assert!(glass.level > 0.7, "{}", glass.level);
        // What is lit is paid for: more than asleep, and far from all of it.
        let taken = sim.current(oled);
        assert!((1.5e-3..4e-3).contains(&taken), "{taken}");

        // Turned up, the line goes up where it is drawn next.
        sim.set(
            knob,
            Kind::ours("potentiometer")
                .with("ohms", 10e3)
                .with("turn", 1.0),
        );
        sim.run_for(Span::from_ms(300));
        assert_eq!(sim.error, None);
        let top = (0..128).filter(|x| panel.dot(*x, 16)).count();
        assert!(top > 10, "{top}");
    }

    #[test]
    fn a_buzzer_has_a_voice_while_it_sounds_and_the_passive_one_the_note_it_is_given() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "melody.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        assert_eq!(sim.voices(), []);
        sim.run_for(Span::from_ms(100));
        // The first note is an E, and through 100 Ω it is not at its loudest.
        let [voice] = sim.voices()[..] else {
            panic!("{:?}", sim.voices());
        };
        assert!((voice.hertz - 329.71).abs() < 0.05, "{voice:?}");
        assert!((0.45..0.65).contains(&voice.level), "{voice:?}");
        // The rest between two notes is silent, and so is time standing still.
        sim.run_for(Span::from_ms(280));
        assert_eq!(sim.voices(), []);
        sim.run_for(Span::from_ms(120));
        assert_eq!(sim.voices().len(), 1);
        sim.running = false;
        assert_eq!(sim.voices(), []);
        assert_eq!(sim.danger(), None);

        // Straight on a pin, with no resistor, its coil asks too much of it.
        let project = r##"{
            "format": 1, "name": "Bare", "license": "CERN-OHL-P-2.0", "author": "Test",
            "firmware": "melody.hex",
            "parts": [{"id": "B1", "kind": "passive_buzzer", "legs": ["c10", "c13"]}],
            "wires": [
                {"from": "D9", "to": "a10", "color": "#e0a526"},
                {"from": "GND", "to": "a13", "color": "#2b2d31"}
            ]
        }"##;
        let project = Project::read(project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        sim.run_for(Span::from_ms(100));
        let Some(Trouble::PinOver { most, .. }) = sim.danger().map(|danger| danger.trouble) else {
            panic!("{:?}", sim.danger());
        };
        assert!(most > 0.1, "{most} A");
        // It is at its loudest so, for as long as the pin lasts.
        assert!(sim.voices()[0].level > 0.95, "{:?}", sim.voices());

        // One that beeps by itself has its own note, as long as it has power.
        let project = r##"{
            "format": 1, "name": "Beep", "license": "CERN-OHL-P-2.0", "author": "Test",
            "firmware": "blink.hex",
            "parts": [{"id": "B1", "kind": "buzzer", "legs": ["c10", "c13"]}],
            "wires": [
                {"from": "D8", "to": "a10", "color": "#d83a34"},
                {"from": "GND", "to": "a13", "color": "#2b2d31"}
            ]
        }"##;
        let project = Project::read(project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        // Pin 8 is up for a quarter of a second and down for another.
        sim.run_for(Span::from_ms(100));
        sim.run_for(Span::from_ms(100));
        let beep = Voice {
            hertz: 2_300.0,
            level: 1.0,
        };
        assert_eq!(sim.voices(), [beep]);
        sim.run_for(Span::from_ms(100));
        sim.run_for(Span::from_ms(100));
        assert_eq!(sim.voices(), []);
    }

    #[test]
    fn the_rainbow_shines_from_each_light_of_the_strip_in_the_color_it_was_sent() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "rainbow.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let parts = &sim.opened.project.parts;
        let strip = parts.iter().position(|p| p.id == "PX1").unwrap();
        // Three lamps to a light: its red, its green and its blue.
        let lamps = sim.scene.lamp_of[strip].clone();
        assert_eq!(lamps.len(), 24);
        let shine =
            |sim: &Sim, light: usize| [0, 1, 2].map(|color| sim.lamps[lamps[light * 3 + color]]);
        let eye = |color: u8| (f32::from(color) / 255.0).powf(0.55);
        let near = |seen: [f32; 3], sent: [u8; 3]| {
            let far = seen
                .iter()
                .zip(sent)
                .map(|(seen, sent)| (seen - eye(sent)).abs());
            far.fold(0.0, f32::max) < 1e-4
        };
        assert_eq!(shine(&sim, 0), [0.0; 3]);

        // The first picture: red at the first light, and on around.
        sim.run_for(Span::from_ms(5));
        assert!(near(shine(&sim, 0), [120, 0, 0]), "{:?}", sim.lamps);
        assert!(near(shine(&sim, 3), [0, 105, 15]), "{:?}", sim.lamps);
        assert!(near(shine(&sim, 7), [75, 0, 45]), "{:?}", sim.lamps);
        // A second later it has gone a quarter of the way around.
        sim.run_for(Span::from_ms(1_000));
        let pixels = sim.built.pixels(strip).unwrap();
        assert_eq!((pixels.shows(), pixels.strays()), (31, 0));
        assert!(near(shine(&sim, 0), [30, 90, 0]), "{:?}", sim.lamps);
        // What the strip takes is what its colors add up to.
        assert!(
            (sim.current(strip) - 0.0832).abs() < 3e-4,
            "{}",
            sim.current(strip)
        );
        assert_eq!(sim.error, None);
        assert_eq!(sim.danger(), None);
    }

    /// The strip of ours, drawn with surfaces that shine by themselves and one
    /// lamp for all of them.
    fn strip_with_its_own_lights() -> Kind {
        let ours = include_bytes!("../../../library/protobench.library");
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (path, file) in protobench_library::unpack(ours).unwrap() {
            if path.starts_with("parts/ws2812/") {
                files.insert(path.to_owned(), file.to_vec());
            }
        }
        let drawing = files.get_mut("parts/ws2812/drawing.json").unwrap();
        let mut told: Value = serde_json::from_slice(drawing).unwrap();
        told["paints"]["window"] = json!({"color": "34363a", "rough": 0.25, "shine": {"light": 0}});
        let shapes = told["shapes"].as_array_mut().unwrap();
        let each = shapes.iter_mut().filter_map(|shape| shape.get_mut("each"));
        for shapes in each.filter_map(|each| each["shapes"].as_array_mut()) {
            shapes.retain(|shape| shape.get("lamp").is_none());
        }
        shapes.push(json!({"lamp": {"at": [0, 2.6, 0], "of": [0, 8], "reach": 20}}));
        *drawing = serde_json::to_vec(&told).unwrap();
        let library = json!({
            "format": 1, "name": ["Strips", "Fitas"], "what": ["One.", "Uma."],
            "license": "MIT", "parts": ["ws2812"],
        });
        files.insert("library.json".into(), serde_json::to_vec(&library).unwrap());
        let packed = protobench_library::pack(&files).unwrap();
        let (_, library) = protobench_library::shelve("bea/strips", &packed).unwrap();
        Kind::of(&library.parts[0])
    }

    /// The strip of the gallery, with lights of its own, and its place.
    fn a_strip_with_its_own_lights() -> (Sim, usize) {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "rainbow.hex")
            .unwrap();
        let mut project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let strip = project.parts.iter().position(|p| p.id == "PX1").unwrap();
        project.parts[strip].kind = strip_with_its_own_lights();
        (Sim::new(Opened { project, program }).unwrap(), strip)
    }

    #[test]
    fn a_surface_is_lit_by_the_light_it_is_of_and_needs_no_lamp() {
        let (mut sim, strip) = a_strip_with_its_own_lights();
        assert_eq!(sim.scene.lamp_of[strip], [] as [usize; 0]);
        assert_eq!((sim.scene.light_of[strip], sim.scene.lights), (Some(0), 8));
        let lamps = &sim.scene.lamps;
        let of: Vec<[usize; 2]> = lamps.iter().filter_map(|lamp| lamp.of).collect();
        assert_eq!(of, [[0, 8]]);
        assert_eq!(sim.lights(), [[0; 3]; 8]);

        sim.run_for(Span::from_ms(5));
        let shown = sim.lights();
        assert_eq!((shown[0], shown[3]), ([120, 0, 0], [0, 105, 15]));
        assert_eq!(shown[7], [75, 0, 45]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_surface_that_is_lit_by_a_light_is_seen() {
        let (mut sim, _) = a_strip_with_its_own_lights();
        let size = (480, 320);
        let dark = crate::picture(&sim, size, false).unwrap();
        sim.run_for(Span::from_ms(5));
        // What was dark has red and green in it.
        let lit = crate::picture(&sim, size, false).unwrap();
        let more = |color: usize| {
            let pairs = lit.iter().zip(&dark).skip(color).step_by(4);
            pairs
                .filter(|(lit, dark)| lit.saturating_sub(**dark) > 60)
                .count()
        };
        assert!(more(0) > 20 && more(1) > 20, "{} {}", more(0), more(1));
    }

    #[test]
    fn the_safe_scans_its_keypad_and_opens_with_the_right_four_keys() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "safe.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let parts = &sim.opened.project.parts;
        let place = |id: &str| parts.iter().position(|p| p.id == id).unwrap();
        let (keypad, green, red) = (place("KP1"), place("D1"), place("D2"));
        // A finger on each key for a tenth of a second, one after another.
        let tap = |sim: &mut Sim, keys: &str| {
            for name in keys.chars() {
                let key = Keys::named(name).unwrap();
                sim.press_key(keypad, key, true);
                sim.run_for(Span::from_ms(100));
                sim.press_key(keypad, key, false);
                sim.run_for(Span::from_ms(60));
            }
            // A meter reads a whole run: one after the last key.
            sim.run_for(Span::from_ms(50));
        };
        let lit = |sim: &Sim| [green, red].map(|led| sim.current(led) > 3e-3);
        sim.run_for(Span::from_ms(50));
        assert_eq!((sim.heard.said().as_str(), lit(&sim)), ("", [false, false]));

        tap(&mut sim, "123");
        assert_eq!(
            (sim.heard.said().as_str(), lit(&sim)),
            ("123", [false, false])
        );
        tap(&mut sim, "4");
        assert_eq!(sim.heard.said(), "1234");
        assert_eq!(lit(&sim), [true, false]);
        // Every key of every row and column is told from the others, and a
        // wrong four light the red one.
        tap(&mut sim, "A0#D");
        assert_eq!(sim.heard.said(), "1234\nA0#D");
        assert_eq!(lit(&sim), [false, true]);
        // The star starts over, whatever was typed.
        tap(&mut sim, "9*");
        assert_eq!(lit(&sim), [false, false]);
        tap(&mut sim, "5678");
        assert_eq!(sim.heard.said(), "1234\nA0#D\n9*\n5678");
        assert_eq!(lit(&sim), [false, true]);
        tap(&mut sim, "B7C");
        assert!(sim.heard.said().ends_with("\nB7C"));
        // No pin gives more than it should, with rows let go and not pushed.
        assert_eq!(sim.error, None);
        assert_eq!(sim.danger(), None);
    }

    #[test]
    fn the_volume_knob_counts_clicks_both_ways_and_its_button_takes_it_to_zero() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "volume.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let parts = &sim.opened.project.parts;
        let knob = parts.iter().position(|p| p.id == "ENC1").unwrap();
        let leds: Vec<usize> = ["D1", "D2", "D3", "D4"]
            .iter()
            .map(|id| parts.iter().position(|p| p.id == *id).unwrap())
            .collect();
        // How many lights are on, once the knob is where it goes. A meter
        // reads a whole run: one after it is there.
        let lit = |sim: &mut Sim| {
            sim.run_for(Span::from_ms(60));
            sim.run_for(Span::from_ms(20));
            let on = leds.iter().filter(|led| sim.current(**led) > 3e-3);
            on.count()
        };
        let said = |sim: &Sim| sim.heard.said().replace('\n', " ");
        sim.run_for(Span::from_ms(50));
        assert_eq!(sim.error, None);
        assert_eq!(said(&sim), "0");

        // Three clicks clockwise: 16 ms each, and a light for each.
        sim.set(knob, Kind::ours("encoder").with("position", 3.0));
        sim.run_for(Span::from_ms(20));
        assert_eq!(said(&sim), "0 1");
        sim.run_for(Span::from_ms(40));
        assert_eq!(said(&sim), "0 1 2 3");
        assert_eq!(lit(&mut sim), 3);
        // One back.
        sim.set(knob, Kind::ours("encoder").with("position", 2.0));
        assert_eq!(lit(&mut sim), 2);
        // Far on: the level stops at its end, and comes back from there.
        sim.set(knob, Kind::ours("encoder").with("position", 12.0));
        sim.run_for(Span::from_ms(200));
        assert_eq!(lit(&mut sim), 4);
        sim.set(knob, Kind::ours("encoder").with("position", 11.0));
        assert_eq!(lit(&mut sim), 3);
        assert_eq!(said(&sim), "0 1 2 3 2 3 4 3");

        // Its button, held for longer than a bounce.
        sim.press(knob, true);
        sim.run_for(Span::from_ms(10));
        assert!(said(&sim).ends_with('3'));
        sim.run_for(Span::from_ms(30));
        sim.press(knob, false);
        assert_eq!(lit(&mut sim), 0);
        assert!(said(&sim).ends_with("3 0"));
        assert_eq!(sim.error, None);
    }

    #[test]
    fn the_weather_station_reads_its_sensor_bit_by_bit_and_says_what_it_read() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "weather.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (sensor, led) = (place("U1"), place("D1"));
        // It waits out the second the sensor wants, asks, and says.
        sim.run_for(Span::from_ms(1_300));
        assert_eq!(sim.error, None);
        assert_eq!(sim.heard.said().trim(), "24 C, 50 %");
        let asked = sim.built.asked(sensor).unwrap().clone();
        assert_eq!(
            (asked.answered(), asked.too_short(), asked.too_soon()),
            (1, 0, 0)
        );
        assert!(sim.current(led).abs() < 1e-5);
        // What it takes while it measures: half a milliampere.
        assert!((sim.current(sensor) - 0.5e-3).abs() < 1e-5);

        // Damper and warmer air, past what it measures: it tells its most,
        // and the light comes on.
        sim.set(
            sensor,
            Kind::ours("dht11")
                .with("celsius", 31.4)
                .with("humidity", 97.0),
        );
        sim.run_for(Span::from_ms(2_100));
        assert_eq!(sim.error, None);
        let said = sim.heard.said();
        assert_eq!(said.lines().last(), Some("31 C, 90 %"), "{said}");
        assert_eq!(asked.answered(), 2);
        // A meter reads a whole run: one after the light came on.
        sim.run_for(Span::from_ms(50));
        assert!(sim.current(led) > 3e-3);
    }

    #[test]
    fn the_thermometer_writes_on_its_display_and_the_picture_gets_the_dots() {
        let example = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "thermometer.hex")
            .unwrap();
        let project = Project::read(example.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (sensor, lcd) = (place("R1"), place("LCD1"));
        // Before the program wrote anything: lit, and empty.
        sim.run_for(Span::from_ms(30));
        let [glass] = sim.screens()[..] else {
            panic!("one display");
        };
        assert!(glass.is_lit && glass.dark == [0; 100]);

        sim.run_for(Span::from_ms(300));
        assert_eq!(sim.error, None);
        let lines = sim.built.screen(lcd).unwrap().lines();
        // Its own drawing of a thermometer, then 23 °C, and the bar under it.
        assert_eq!(lines[0], "   \u{fffd}  23.0°C    ");
        assert_eq!(lines[1], "█████████\u{fffd}      ");
        let [glass] = sim.screens()[..] else {
            panic!("one display");
        };
        assert!(glass.is_lit);
        let dot = |x: usize, y: usize| glass.dark[(x + 80 * y) / 32] >> ((x + 80 * y) % 32) & 1;
        // The first place of the bar is all dark, down to the row of the
        // cursor; the last is empty; and the 2 has its foot.
        assert!((0..5).all(|x| (8..16).all(|y| dot(x, y) == 1)));
        assert!((75..80).all(|x| (8..16).all(|y| dot(x, y) == 0)));
        let foot: Vec<u32> = (30..35).map(|x| dot(x, 6)).collect();
        assert_eq!(foot, [1; 5]);
        assert!((30..35).all(|x| dot(x, 7) == 0));

        // Warmer, and it follows.
        sim.set(
            sensor,
            Kind::ours("temperature_sensor").with("celsius", 31.0),
        );
        sim.run_for(Span::from_ms(300));
        assert_eq!(sim.error, None);
        let lines = sim.built.screen(lcd).unwrap().lines();
        assert_eq!(lines[0], "   \u{fffd}  31.0°C    ");
        assert_eq!(lines[1], "████████████\u{fffd}   ");
        // What it takes, as a meter reads it: the light behind it and little more.
        let taken = sim.current(lcd);
        assert!((0.021..0.023).contains(&taken), "{taken} A");
    }

    #[test]
    fn a_capacitor_fills_with_a_rush_and_empties_ever_slower() {
        let stored = crate::EXAMPLES
            .iter()
            .find(|e| e.project.contains("Stored"))
            .unwrap();
        let project = Project::read(stored.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (button, capacitor, led) = (place("S1"), place("C1"), place("D1"));
        let along = |sim: &Sim, part: usize| {
            let links = sim.paths.links().iter().zip(&sim.flow);
            let mut links = links.filter(|(link, _)| link.along == Along::Part(part));
            *links.next().unwrap().1
        };
        let run = |sim: &mut Sim, frames: u32| {
            for _ in 0..frames {
                sim.frame(1.0 / 60.0);
            }
        };
        run(&mut sim, 5);
        assert!(along(&sim, led).abs() < STILL);

        sim.hold(Some(button));
        run(&mut sim, 3);
        let rush = along(&sim, capacitor);
        run(&mut sim, 12);
        let later = along(&sim, capacitor);
        assert!(rush > 0.02 && later < rush / 3.0, "{rush} and then {later}");
        run(&mut sim, 45);
        assert!(sim.built.voltage(capacitor) > 4.3);

        // Let go, it gives back what it took: the other way, and ever slower.
        sim.hold(None);
        let mut last = f64::INFINITY;
        for _ in 0..5 {
            run(&mut sim, 40);
            let given = -along(&sim, capacitor);
            assert!((given - along(&sim, led)).abs() < 2e-5);
            assert!(given > STILL && given < last * 0.9, "{given} after {last}");
            assert!(pace(given) > 0.0 && pace(given) < pace(last.min(1.0)));
            last = given;
        }
    }

    #[test]
    fn a_knob_dims_the_led_and_a_button_makes_it_breathe() {
        let dimmer = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "dimmer.hex")
            .unwrap();
        let project = Project::read(dimmer.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (knob, led, button) = (place("R1"), place("D1"), place("S1"));
        let lamp = sim.scene.lamp_of[led][0];
        let shines = |sim: &mut Sim| {
            sim.run_for(Span::from_ms(50));
            sim.lamps[lamp]
        };
        // A fifth of a second, for the eye to get used to it.
        let settled = |sim: &mut Sim| (0..4).map(|_| shines(sim)).last().unwrap();
        let dim = settled(&mut sim);
        let ohms = sim.opened.project.parts[knob]
            .kind
            .at("ohms")
            .expect("a knob");
        sim.set(
            knob,
            Kind::ours("potentiometer")
                .with("ohms", ohms)
                .with("turn", 0.9),
        );
        let bright = settled(&mut sim);
        assert!(dim > 0.2 && bright > dim * 1.5, "{dim} and then {bright}");
        // It stays as it is: PWM does not show as a flicker.
        assert!((shines(&mut sim) - bright).abs() < 0.02);

        sim.hold(Some(button));
        sim.run_for(Span::from_ms(20));
        sim.hold(None);
        // Five seconds, of breaths of two: it turns up or down some five times.
        let seen: Vec<f32> = (0..100).map(|_| shines(&mut sim)).collect();
        let turns = seen.windows(3).filter(|w| (w[1] > w[0]) != (w[2] > w[1]));
        assert!((4..=6).contains(&turns.count()), "{seen:?}");
        let (low, high) = seen.iter().fold((1.0_f32, 0.0_f32), |(low, high), &now| {
            (low.min(now), high.max(now))
        });
        assert!(low < 0.2 && high > bright, "{seen:?}");
        assert!(sim.error.is_none(), "{:?}", sim.error);
    }

    #[test]
    fn a_shift_register_runs_a_light_along_eight_leds() {
        let chaser = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "chaser.hex")
            .unwrap();
        let project = Project::read(chaser.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let lamps: Vec<usize> = (1..=8)
            .map(|n| sim.scene.lamp_of[place(&format!("D{n}"))][0])
            .collect();
        let chip = place("U1");
        // The wire that feeds the chip, into its VCC.
        let feeds = Terminal::parse("j2").unwrap();
        let wires = &sim.opened.project.wires;
        let supply = wires.iter().position(|w| w.from == feeds).unwrap();
        // And the one from each output to the resistor of its LED.
        let to_led: Vec<usize> = (0..8)
            .map(|n| {
                let ends = |w: &&protobench_project::Wire| {
                    matches!(w.to, Terminal::Hole { row: 0..5, column } if column == 13 + 2 * n)
                };
                wires.iter().position(|w| ends(&w)).unwrap()
            })
            .collect();

        // Each stays lit 80 ms. Looked at in the middle of that, one shines
        // and seven are dark: from the first to the last, and back.
        sim.run_for(Span::from_ms(20));
        let mut seen = Vec::new();
        for _ in 0..15 {
            sim.run_for(Span::from_ms(40));
            let shine: Vec<f32> = lamps.iter().map(|lamp| sim.lamps[*lamp]).collect();
            let lit: Vec<usize> = (0..8).filter(|n| shine[*n] > 0.5).collect();
            let dark = shine.iter().filter(|light| **light < 0.01).count();
            assert_eq!((lit.len(), dark), (1, 7), "{shine:?}");
            seen.push(lit[0]);
            // What lights it comes out of the chip, which takes it from 5 V:
            // that is drawn going along the wire.
            let (given, taken) = (sim.currents(chip)[1 + lit[0]], sim.wire_current(supply));
            assert!((0.0065..0.0068).contains(&given), "{given} A");
            assert!((taken.abs() - given).abs() < 1e-4, "{taken} A in");
            let out = sim.wire_current(to_led[lit[0]]);
            assert!((out - given).abs() < 1e-4, "{out} A out");
            assert!((sim.current(chip) - given - 50e-6).abs() < 1e-5);
            assert!(sim.danger().is_none(), "{:?}", sim.danger());
            sim.run_for(Span::from_ms(40));
        }
        assert_eq!(seen, [0, 1, 2, 3, 4, 5, 6, 7, 6, 5, 4, 3, 2, 1, 0]);
        // The clock is on pin 13, and so is the LED of the board: 8 ticks of
        // an eighth of a millionth of a second, too short to see.
        assert!(sim.lamps[0] < 0.01, "{:?}", sim.lamps);
        assert!(sim.error.is_none(), "{:?}", sim.error);
    }

    #[test]
    fn a_meter_reads_the_average_of_a_pin_that_flickers() {
        let dimmer = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "dimmer.hex")
            .unwrap();
        let project = Project::read(dimmer.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (resistor, led) = (place("R2"), place("D1"));
        // Picture by picture, as the window goes. At an instant the LED is on
        // or off: full current, or none.
        let mut on = 0.0_f64;
        let mut instants = [0, 0];
        let mut read = Vec::new();
        for picture in 0..90 {
            sim.frame(1.0 / 60.0);
            let now = sim.built.current(led);
            on = on.max(now);
            instants[usize::from(now > 1e-4)] += 1;
            if picture >= 30 {
                read.push(sim.current(led));
            }
        }
        assert!(
            on > 0.007 && instants[0] > 10 && instants[1] > 10,
            "{on}, {instants:?}"
        );
        // The knob is at 30%, and so is what the meter reads of that current:
        // the same number, picture after picture.
        let (low, high) = read.iter().fold((f64::MAX, 0.0_f64), |(low, high), &now| {
            (low.min(now), high.max(now))
        });
        assert!(
            low > 0.27 * on && high < 0.33 * on,
            "{low} to {high} of {on}"
        );
        assert!(high - low < 0.02 * high, "{low} to {high}");
        // The averages of a resistor still obey Ohm, and it has the current
        // of the LED after it.
        let ohms = sim.voltage(resistor) / sim.current(resistor);
        assert!((ohms - 220.0).abs() < 1.0, "{ohms}");
        assert!((sim.current(resistor) - sim.current(led)).abs() < 1e-6);
        // And of the LED it reads less than it takes to light up: it is on
        // for a third of the time.
        assert!(
            sim.voltage(led) > 0.5 && sim.voltage(led) < 1.2,
            "{}",
            sim.voltage(led)
        );
    }

    #[test]
    fn a_board_says_hello_and_answers_what_is_typed() {
        let talk = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "talk.hex")
            .unwrap();
        let project = Project::read(talk.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let place = |id: &str| {
            let parts = &sim.opened.project.parts;
            parts.iter().position(|p| p.id == id).unwrap()
        };
        let (knob, led) = (place("R1"), place("D1"));
        let lamp = sim.scene.lamp_of[led][0];
        // Picture by picture, as the window goes.
        let run = |sim: &mut Sim, pictures: u32| {
            for _ in 0..pictures {
                sim.frame(1.0 / 60.0);
            }
        };
        let last = |sim: &Sim| sim.heard.lines().last().map(|(line, _)| line.to_owned());

        // Nothing is on before the program turns it on, and then it is as the
        // program set it: the monitor was told no rate.
        let framing = sim.built.serial.framing();
        assert!(!framing.sends && !framing.listens);
        assert!(!sim.heard.fresh);
        run(&mut sim, 1);
        // A picture is some sixteen characters at this rate.
        assert_eq!(sim.heard.said(), "Hello. Type on,");
        run(&mut sim, 5);
        assert_eq!(sim.heard.said(), "Hello. Type on, off or knob.");
        assert!(sim.heard.fresh);
        let framing = sim.built.serial.framing();
        assert!(framing.sends && framing.listens);
        assert_eq!(crate::monitor::setting(&framing), "9600 baud · 8N1");
        assert!(sim.lamps[lamp] < 0.01);

        sim.type_line("on");
        run(&mut sim, 6);
        assert_eq!(last(&sim).unwrap(), "The light is on.");
        assert!(sim.lamps[lamp] > 0.9, "{:?}", sim.lamps);
        // What was typed shows among what was said, and is not what was said.
        let lines: Vec<_> = sim.heard.lines().collect();
        assert_eq!(lines[1], ("on", true));
        assert_eq!(sim.heard.said().lines().count(), 2);

        // It says where the knob is when asked, and by itself when it turns.
        sim.type_line("knob");
        run(&mut sim, 6);
        let number = |line: Option<String>| -> u32 {
            let line = line.unwrap();
            let number = line.strip_prefix("The knob is at ").unwrap();
            number.strip_suffix(" of 1023.").unwrap().parse().unwrap()
        };
        assert!(number(last(&sim)).abs_diff(307) < 16);
        let (ohms, turn) = (10_000.0, 0.8);
        sim.set(
            knob,
            Kind::ours("potentiometer")
                .with("ohms", ohms)
                .with("turn", turn),
        );
        run(&mut sim, 12);
        assert!(number(last(&sim)).abs_diff(818) < 16);

        sim.type_line("off");
        sim.type_line("bright");
        run(&mut sim, 9);
        let said = sim.heard.said();
        let said: Vec<_> = said.lines().rev().take(2).collect();
        assert_eq!(said, ["What is \"bright\"?", "The light is off."]);
        assert!(sim.lamps[lamp] < 0.01);
        assert_eq!(sim.built.serial.broken(), 0);
        assert!(sim.error.is_none(), "{:?}", sim.error);

        // Paused, what is typed waits; and starting over, it is all said anew.
        sim.running = false;
        sim.type_line("on");
        run(&mut sim, 6);
        assert_eq!(last(&sim).unwrap(), "on");
        sim.restart();
        assert_eq!(sim.heard.lines().count(), 0);
        sim.running = true;
        run(&mut sim, 6);
        assert_eq!(sim.heard.said(), "Hello. Type on, off or knob.");
    }

    #[test]
    fn a_pulse_shorter_than_a_picture_is_seen() {
        // What moves is what passed, not what passes at the end.
        let mut sim = sim();
        sim.speed = 1.0;
        sim.run_for(Span::from_ms(240));
        // The LED went off in the middle of this stretch.
        sim.run_for(Span::from_ms(20));
        assert!(sim.wire_current(0) > 0.003, "{}", sim.wire_current(0));
    }
}

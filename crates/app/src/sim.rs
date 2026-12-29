//! The bench, running at the pace of the window.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time};
use protobench_project::{Along, Built, Kind, Paths, Project, Terminal};
use protobench_view::Scene;
use web_time::Instant;

use crate::Opened;

/// How much of a frame the simulator may take, in seconds.
const BUDGET: f64 = 0.011;
/// The bench advances, and is measured, this much at a time.
const STEP: Span = Span::from_ms(1);
/// How many steps are remembered for the scope.
const MEMORY: usize = 3_000;
/// Between two of the dots that show current moving, in millimeters.
pub(crate) const GAP: f32 = 6.0;
/// Less current than this is not shown moving, in amperes.
pub(crate) const STILL: f64 = 1e-5;
/// Average current at which an LED looks fully lit, in amperes.
const FULL: f64 = 0.013;

/// What a real table would not forgive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Danger {
    /// 5 V straight into ground.
    Short,
    /// More current than a part takes, in amperes.
    Burns {
        /// Which.
        part: usize,
        /// How much went through it lately.
        most: f64,
        /// How much it takes.
        limit: f64,
    },
    /// More current than a pin of the chip takes, in amperes.
    Pin {
        /// Which.
        pin: Terminal,
        /// How much.
        most: f64,
    },
    /// An electrolytic capacitor the wrong way around.
    Reversed {
        /// Which.
        part: usize,
    },
}

/// What a pin of the chip takes, in amperes.
pub(crate) const PIN_LIMIT: f64 = 0.040;

pub(crate) struct Sim {
    pub(crate) opened: Opened,
    pub(crate) built: Built,
    pub(crate) scene: Scene,
    pub(crate) running: bool,
    /// Simulated seconds in a real one: what was asked for.
    pub(crate) speed: f64,
    /// And what it reaches, when that is less.
    pub(crate) reached: Option<f64>,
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
    /// The most each part had to take lately, and the busiest pin of the chip.
    worst: Vec<f64>,
    busiest: Option<(Terminal, f64)>,
    /// The current through each part, in milliamperes, step by step.
    pub(crate) traces: Vec<VecDeque<f32>>,
    /// Which button of the scene each part is.
    button_of: Vec<Option<usize>>,
    /// Simulated time owed to the screen, in seconds.
    owed: f64,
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
        let scene = Scene::new(&opened.project);
        let mut buttons = 0;
        let button_of = opened.project.parts.iter().map(|part| {
            matches!(part.kind, Kind::Button).then(|| {
                buttons += 1;
                buttons - 1
            })
        });
        let button_of = button_of.collect();
        let paths = Paths::new(&opened.project);
        let links = paths.links().len();
        Ok(Self {
            paths,
            flow: vec![0.0; links],
            moved: vec![0.0; links],
            lamps: vec![0.0; scene.lamps.len()],
            pressed: vec![false; scene.buttons],
            worst: vec![0.0; opened.project.parts.len()],
            busiest: None,
            traces: vec![VecDeque::new(); opened.project.parts.len()],
            running: true,
            speed: 1.0,
            reached: None,
            error: None,
            button_of,
            owed: 0.0,
            opened,
            built,
            scene,
        })
    }

    /// Back to power-on, keeping the pace.
    pub(crate) fn restart(&mut self) {
        if let Err(error) = self.replace(self.opened.project.clone()) {
            self.error = Some(error);
        }
    }

    /// Puts another project on the bench and turns it on, keeping the pace. One
    /// that cannot be built changes nothing.
    pub(crate) fn replace(&mut self, project: Project) -> Result<(), String> {
        let program = if project.firmware == self.opened.project.firmware {
            self.opened.program.clone()
        } else {
            Opened::program_called(&project.firmware)
                .ok_or_else(|| format!("{} is not here", project.firmware))?
        };
        let fresh = Self::new(Opened { project, program })?;
        let (running, speed) = (self.running, self.speed);
        *self = Self {
            running,
            speed,
            ..fresh
        };
        Ok(())
    }

    /// Sets a switch or a light sensor with everything running.
    pub(crate) fn set(&mut self, part: usize, kind: Kind) {
        if let Err(error) = self.built.set(part, kind) {
            self.error = Some(error.to_string());
            return;
        }
        self.opened.project.parts[part].kind = kind;
        if matches!(kind, Kind::Switch { .. }) {
            // Its lever moves.
            self.scene = Scene::new(&self.opened.project);
        }
    }

    /// What would go wrong with this on a real table, if anything.
    pub(crate) fn danger(&self) -> Option<Danger> {
        if self.paths.is_shorted() {
            return Some(Danger::Short);
        }
        if let Some((pin, most)) = self.busiest.filter(|(_, most)| *most > PIN_LIMIT) {
            return Some(Danger::Pin { pin, most });
        }
        let parts = self.opened.project.parts.iter().zip(&self.worst);
        parts.enumerate().find_map(|(part, (what, &most))| {
            if matches!(what.kind, Kind::Electrolytic { .. }) {
                let is_reversed = self.built.voltage(part) < -0.8;
                return is_reversed.then_some(Danger::Reversed { part });
            }
            let limit = what.kind.limit()?;
            (most > limit).then_some(Danger::Burns { part, most, limit })
        })
    }

    pub(crate) fn seconds(&self) -> f64 {
        (self.built.bench.now() - Time::ZERO).as_secs_f64()
    }

    pub(crate) fn is_button(&self, part: usize) -> bool {
        self.button_of.get(part).is_some_and(Option::is_some)
    }

    pub(crate) fn is_held(&self, part: usize) -> bool {
        let button = self.button_of.get(part).copied().flatten();
        button.is_some_and(|button| self.pressed[button])
    }

    /// Holds down one part, or none.
    pub(crate) fn hold(&mut self, held: Option<usize>) {
        for part in 0..self.button_of.len() {
            let Some(button) = self.button_of[part] else {
                continue;
            };
            let down = held == Some(part);
            if self.pressed[button] != down {
                self.pressed[button] = down;
                if let Err(error) = self.built.press(part, down) {
                    self.error = Some(error.to_string());
                }
            }
        }
    }

    /// Advances by a frame that took `seconds`.
    pub(crate) fn frame(&mut self, seconds: f64) {
        if !self.running || self.error.is_some() {
            return;
        }
        // After a hiccup it goes on from here, rather than rushing to catch up.
        self.owed += seconds.min(0.1) * self.speed;
        let wanted = self.owed;
        let started = Instant::now();
        let before = self.charges();
        let passed = self.passed();
        let mut done = 0.0;
        while self.owed >= STEP.as_secs_f64() && self.error.is_none() {
            self.step(STEP);
            self.owed -= STEP.as_secs_f64();
            done += STEP.as_secs_f64();
            if started.elapsed().as_secs_f64() > BUDGET {
                break;
            }
        }
        if self.speed < 1.0 && done == 0.0 && self.owed > 0.0 {
            // Slower than a step a frame: go by what there is.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let span = Span::from_ps((self.owed * 1e12) as u64);
            self.advance(span);
            done = self.owed;
            self.owed = 0.0;
        }
        if self.owed >= STEP.as_secs_f64() {
            let now = done / seconds.max(1e-3);
            self.reached = Some(self.reached.map_or(now, |r| r * 0.9 + now * 0.1));
            self.owed = 0.0;
        } else if wanted > 0.0 {
            self.reached = None;
        }
        self.look(&before, done);
        self.follow(&passed, done, seconds);
    }

    /// Runs for a while, however long it takes: for a picture with no window.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run_for(&mut self, span: Span) {
        let before = self.charges();
        let passed = self.passed();
        let mut left = span.as_ps();
        while left > 0 && self.error.is_none() {
            let step = left.min(STEP.as_ps());
            self.step(Span::from_ps(step));
            left -= step;
        }
        self.look(&before, span.as_secs_f64());
        self.follow(&passed, span.as_secs_f64(), 1.0);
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

    /// The current along a wire, from its start to its end.
    pub(crate) fn wire_current(&self, wire: usize) -> f64 {
        let mut links = self.paths.links().iter().zip(&self.flow);
        let found = links.find(|(link, _)| link.along == Along::Wire(wire));
        found.map_or(0.0, |(_, flow)| *flow)
    }

    fn step(&mut self, span: Span) {
        self.advance(span);
        for (part, trace) in self.traces.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            trace.push_back((self.built.current(part) * 1e3) as f32);
            if trace.len() > MEMORY {
                trace.pop_front();
            }
            // Forgotten in about a second.
            let worst = &mut self.worst[part];
            *worst = (*worst * 0.998).max(self.built.worst(part));
        }
        let faded = self.busiest.map(|(pin, most)| (pin, most * 0.998));
        let now = self.built.busiest_pin();
        let most = |a: &(Terminal, f64), b: &(Terminal, f64)| a.1.total_cmp(&b.1);
        self.busiest = [faded, now].into_iter().flatten().max_by(most);
    }

    fn advance(&mut self, span: Span) {
        let until = self.built.bench.now() + span;
        if let Err(error) = self.built.run_until(until) {
            self.error = Some(error.to_string());
        }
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
            let degrees = match self.opened.project.parts[part].kind {
                // Three quarters of a turn from end to end, clockwise.
                Kind::Potentiometer { turn, .. } => 135.0 - turn * 270.0,
                Kind::Servo => self.built.moves(part).angle,
                _ => -self.built.moves(part).angle,
            };
            all.resize(all.len().max(spinner + 1), 0.0);
            #[allow(clippy::cast_possible_truncation)]
            let degrees = degrees as f32;
            all[spinner] = degrees;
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
    }
}

#[cfg(test)]
mod tests {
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
        let Kind::Potentiometer { ohms, .. } = sim.opened.project.parts[knob].kind else {
            panic!("R1 is the knob");
        };
        sim.set(knob, Kind::Potentiometer { ohms, turn: 0.9 });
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

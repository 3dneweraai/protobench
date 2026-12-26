//! The bench, running at the pace of the window.

use std::collections::VecDeque;

use protobench_contracts::{Span, Time};
use protobench_core::PartId;
use protobench_project::{Built, Kind};
use protobench_view::Scene;
use web_time::Instant;

use crate::Opened;

/// How much of a frame the simulator may take, in seconds.
const BUDGET: f64 = 0.011;
/// The bench advances, and is measured, this much at a time.
const STEP: Span = Span::from_ms(1);
/// How many steps are remembered for the scope.
const MEMORY: usize = 3_000;
/// Average current at which an LED looks fully lit, in amperes.
const FULL: f64 = 0.013;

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
    /// The current through each part, in milliamperes, step by step.
    pub(crate) traces: Vec<VecDeque<f32>>,
    /// Which button of the scene each part is.
    button_of: Vec<Option<usize>>,
    /// Simulated time owed to the screen, in seconds.
    owed: f64,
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
        Ok(Self {
            lamps: vec![0.0; scene.lamps.len()],
            pressed: vec![false; scene.buttons],
            traces: vec![VecDeque::new(); built.parts.len()],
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
        match Self::new(self.opened.clone()) {
            Ok(fresh) => {
                let (running, speed) = (self.running, self.speed);
                *self = Self {
                    running,
                    speed,
                    ..fresh
                };
            }
            Err(error) => self.error = Some(error),
        }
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
                if let Err(error) = self.built.press(self.built.parts[part], down) {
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
    }

    /// Runs for a while, however long it takes: for a picture with no window.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn run_for(&mut self, span: Span) {
        let before = self.charges();
        let mut left = span.as_ps();
        while left > 0 && self.error.is_none() {
            let step = left.min(STEP.as_ps());
            self.step(Span::from_ps(step));
            left -= step;
        }
        self.look(&before, span.as_secs_f64());
    }

    fn step(&mut self, span: Span) {
        self.advance(span);
        for (trace, &part) in self.traces.iter_mut().zip(&self.built.parts) {
            let current = self.built.bench.part_current(part);
            #[allow(clippy::cast_possible_truncation)]
            trace.push_back(current.map_or(0.0, |i| (i.0 * 1e3) as f32));
            if trace.len() > MEMORY {
                trace.pop_front();
            }
        }
    }

    fn advance(&mut self, span: Span) {
        let bench = &mut self.built.bench;
        if let Err(error) = bench.run_until(bench.now() + span) {
            self.error = Some(error.to_string());
        }
    }

    /// The part behind each lamp of the scene.
    fn lit(&self) -> Vec<PartId> {
        let mut parts = vec![self.built.board_led; self.scene.lamps.len()];
        for (part, lamp) in self.built.parts.iter().zip(&self.scene.lamp_of) {
            if let Some(lamp) = lamp {
                parts[*lamp] = *part;
            }
        }
        parts
    }

    fn charges(&self) -> Vec<f64> {
        let charge = |part| self.built.bench.usage(part).map_or(0.0, |u| u.charge.0);
        self.lit().into_iter().map(charge).collect()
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
        Sim::new(Opened::example().unwrap()).unwrap()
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
}

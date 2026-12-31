//! What a signal is made of, and what a filter does to each frequency: two
//! views of one sheet over the bench.

use std::collections::VecDeque;

use eframe::egui::{
    self, Align, Color32, Context, Id, Key, Layout, Modal, Modifiers, Painter, Pos2, RichText,
    ScrollArea, Sense, Stroke, Ui, UiBuilder, vec2,
};
use protobench_contracts::{Time, Volt};
use protobench_core::{Moment, ProbeId};
use protobench_instruments::{Spectrum, Tones, hertz};
use protobench_project::{Kind, Sweep, Sweeping, Terminal};
use web_time::Instant;

use crate::{
    app::App,
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sheet, Sign, on_desk},
    plot::Plot,
    scope::{name_of, points},
    sim::Sim,
    text::{quantity, tr},
    theme::{self, Glass, Tokens, icon},
};

mod draw;
#[cfg(not(target_arch = "wasm32"))]
mod tools;

/// What the spectrum adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("spectrum")
    .actions(ACTIONS)
    .shows(&[("the spectrum", |app| app.states.get::<Looks>().open)])
    .sheet(Sheet::new(
        |app| app.states.get::<Looks>().open,
        |app| app.states.get_mut::<Looks>().open = false,
        App::spectrum,
    ))
    .each_frame(App::spectrum_frame)
    .bar(&[OnBar::new("spectrum", Bar::Instruments, 30)])
    .tools(on_desk!(tools::TOOLS));

const ACTIONS: &[Action] = &[
    Action::new(
        "spectrum",
        Section::Panels,
        ["Spectrum of a signal", "Espectro de um sinal"],
        "fft fourier frequency harmonics distortion frequencia harmonicos distorcao",
        Sign::Drawn(sign),
        |app, _| app.open_spectrum(View::Signal),
    )
    .key(Modifiers::NONE, Key::Q)
    .on(|app| app.states.get::<Looks>().open)
    .at(48),
    Action::new(
        "bode",
        Section::Panels,
        ["Bode plot of a filter", "Curva de Bode de um filtro"],
        // By "diagrama" alone, what is meant is the schematic.
        "sweep frequency response gain phase corner cutoff low pass varredura resposta ganho fase \
         corte passa baixa diagrama",
        Sign::Drawn(sign),
        |app, _| app.open_spectrum(View::Filter),
    )
    .at(49),
];

/// Narrower than this, the sheet is all of the window.
const WHOLE: f32 = 700.0;
/// How many frequencies a spectrum has.
const FINE: usize = 2_048;
/// How many moves of a voltage are kept at most: a very fast signal is looked
/// at for less time.
const KEPT: usize = 1 << 18;
/// How often it is worked out again, in seconds.
const PACE: f64 = 0.25;
/// For how long in a frame a filter is measured, in seconds.
const BUDGET: f64 = 0.012;

/// A few tones, side by side.
fn sign(painter: &Painter, middle: Pos2, ink: Color32) {
    let stroke = Stroke::new(1.6, ink);
    for (x, tall) in [(-7.0, 13.0), (-2.5, 5.0), (2.0, 9.0), (6.5, 3.0)] {
        let base = middle.y + 6.5;
        painter.vline(middle.x + x, (base - tall)..=base, stroke);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Signal,
    Filter,
}

/// Whose spectrum it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Point(Terminal),
    /// A curve of the plotter: its time goes by lines.
    Curve(usize),
}

/// The sheet, and how it was left.
#[derive(Debug, Default)]
struct Looks {
    open: bool,
    view: View,
    of: Option<Of>,
    /// For how long it is looked at, in milliseconds.
    long: u64,
    probe: Option<ProbeId>,
    /// Which bench the probe is on.
    epoch: u64,
    since: u64,
    seen: VecDeque<Moment>,
    spectrum: Option<(Spectrum, Option<Tones>)>,
    /// When it was worked out, and how long that took.
    made: (f64, f64),
    ends: [Option<Terminal>; 2],
    /// Which of the two ends is being chosen.
    picking: Option<usize>,
    range: Option<[f64; 2]>,
    sweeping: Option<Box<Sweeping>>,
    is_sweeping: bool,
    /// Why it was not measured.
    wrong: Option<String>,
}

/// The filter there is on the bench, as somebody would measure it: the two
/// ends of a resistor that has a capacitor from one of them to ground.
fn filter(sim: &Sim) -> Option<[Terminal; 2]> {
    let net = |at: Terminal| sim.built.net(at);
    let ground = net(Terminal::Ground)?;
    let parts = &sim.opened.project.parts;
    let capacitors = parts.iter().filter(|part| {
        matches!(
            part.kind,
            Kind::Capacitor { .. } | Kind::Electrolytic { .. }
        )
    });
    let mut ends = capacitors.flat_map(|part| match part.legs[..] {
        [one, other] => vec![[one, other], [other, one]],
        _ => Vec::new(),
    });
    ends.find_map(|[hot, cold]| {
        if net(cold) != Some(ground) || net(hot).is_none() {
            return None;
        }
        let mut resistors = parts
            .iter()
            .filter(|p| matches!(p.kind, Kind::Resistor { .. }));
        resistors.find_map(|part| match part.legs[..] {
            [one, other] if net(one) == net(hot) => Some([other, hot]),
            [one, other] if net(other) == net(hot) => Some([one, hot]),
            _ => None,
        })
    })
}

/// A curve of the plotter as something that moved: a second for each line.
fn moves(plot: &Plot, curve: usize) -> Vec<Moment> {
    let mut last = None;
    let lines = plot.lines.iter().zip(0_u64..);
    let moves = lines.filter_map(|(line, n)| {
        let value = *line.get(curve)?;
        let value = value.is_finite().then(|| Volt(f64::from(value)));
        let after = value.or(last);
        let before = std::mem::replace(&mut last, after);
        Some(Moment {
            at: Time::from_ps(n * SECOND),
            before: before.or(last),
            after: last,
        })
    });
    moves.collect()
}

/// In picoseconds.
const SECOND: u64 = 1_000_000_000_000;

impl Looks {
    /// Looks at something from now on.
    fn look_at(&mut self, of: Of, sim: &mut Sim) {
        self.let_go(sim);
        self.of = Some(of);
        self.epoch = sim.epoch;
        if let Of::Point(at) = of {
            self.probe = sim.built.watch(at);
        }
        self.since = sim.built.bench.now().as_ps();
    }

    fn let_go(&mut self, sim: &mut Sim) {
        let probe = self.probe.take();
        if let Some(probe) = probe.filter(|_| self.epoch == sim.epoch) {
            sim.built.bench.unwatch(probe);
        }
        self.seen.clear();
        self.spectrum = None;
    }

    /// Takes in what it did, and works out what it is made of. The curve is
    /// what it is of when it is one.
    fn follow(&mut self, sim: &mut Sim, curve: &[Moment], now: f64) {
        let Some(of) = self.of else { return };
        if self.epoch != sim.epoch {
            self.look_at(of, sim);
        }
        let until = sim.built.bench.now().as_ps();
        if let Some(probe) = self.probe {
            let new = sim.built.bench.seen(probe);
            // A run that went back does again what it did: what was seen after
            // where it went to is of the time that was left.
            let first = new.iter().map(|moment| moment.at.as_ps()).next();
            let cut = first.unwrap_or(until).min(until);
            let kept = self.seen.partition_point(|moment| moment.at.as_ps() <= cut);
            self.seen.truncate(kept);
            self.since = self.since.min(until);
            self.seen.extend(new);
            let from = until.saturating_sub(self.long * SECOND / 1_000);
            // The one before the first is where the first comes from.
            let old = self.seen.partition_point(|moment| moment.at.as_ps() < from);
            let many = self.seen.len().saturating_sub(KEPT);
            self.seen.drain(..old.saturating_sub(1).max(many));
        }
        let (made, took) = self.made;
        if now - made < PACE + took * 10.0 && self.spectrum.is_some() {
            return;
        }
        let begun = Instant::now();
        let spectrum = match of {
            Of::Point(_) => {
                let first = self.seen.front().map_or(until, |first| first.at.as_ps());
                let from = until.saturating_sub(self.long * SECOND / 1_000);
                let from = from.max(first).max(self.since);
                let is_enough = until - from >= self.long * SECOND / 4_000;
                let seen = self.seen.make_contiguous();
                is_enough.then(|| Spectrum::of(seen, from, until, FINE))
            }
            Of::Curve(_) => {
                let until = curve.len() as u64 * SECOND;
                (curve.len() >= 32).then(|| Spectrum::of(curve, 0, until, FINE))
            }
        };
        self.spectrum = spectrum.flatten().map(|spectrum| {
            let tones = spectrum.tones();
            (spectrum, tones)
        });
        self.made = (now, begun.elapsed().as_secs_f64());
    }

    /// Measures the filter between the two ends, from the beginning.
    fn measure(&mut self, sim: &Sim) {
        let [Some(into), Some(out)] = self.ends else {
            return;
        };
        let [from, to] = self.range.unwrap_or([1.0, 100_000.0]);
        let sweep = Sweep {
            from,
            to,
            ..Sweep::new(into, out)
        };
        self.wrong = None;
        self.is_sweeping = false;
        match Sweeping::new(&sim.opened.project, &sweep) {
            Ok(sweeping) => {
                self.sweeping = Some(Box::new(sweeping));
                self.is_sweeping = true;
            }
            Err(problem) => self.wrong = Some(problem.to_string()),
        }
    }

    /// Goes on with it for a little.
    fn go_on(&mut self) {
        let begun = Instant::now();
        let Some(sweeping) = self.sweeping.as_mut().filter(|_| self.is_sweeping) else {
            return;
        };
        while begun.elapsed().as_secs_f64() < BUDGET {
            match sweeping.step() {
                Ok(true) => {}
                Ok(false) => {
                    self.is_sweeping = false;
                    return;
                }
                Err(problem) => {
                    self.is_sweeping = false;
                    self.wrong = Some(problem.to_string());
                    return;
                }
            }
        }
    }
}

impl App {
    fn open_spectrum(&mut self, view: View) {
        let looks = self.states.get_mut::<Looks>();
        looks.open = !(looks.open && looks.view == view);
        looks.view = view;
        if !looks.open {
            return;
        }
        if looks.long == 0 {
            looks.long = 100;
        }
        let is_there = |at: &Terminal| self.sim.built.net(*at).is_some();
        let of = looks.of.filter(|of| match of {
            Of::Point(at) => is_there(at),
            Of::Curve(_) => true,
        });
        if !looks.ends.iter().flatten().all(is_there) {
            (looks.ends, looks.sweeping) = ([None; 2], None);
        }
        if looks.ends == [None; 2]
            && let Some(ends) = filter(&self.sim)
        {
            looks.ends = ends.map(Some);
        }
        if looks.probe.is_none() {
            // What the scope is on, or the first pin in use.
            let mut channels = self.sim.channels.iter().map(|channel| channel.at);
            let first = channels.next().or_else(|| {
                let (pins, legs) = points(&self.sim);
                pins.into_iter().chain(legs).next()
            });
            if let Some(of) = of.or(first.map(Of::Point)) {
                looks.look_at(of, &mut self.sim);
            }
        }
    }

    fn spectrum_frame(&mut self, ctx: &Context) {
        let looks = self.states.get::<Looks>();
        let curve = match looks.of {
            Some(Of::Curve(curve)) if looks.open => moves(self.plot(), curve),
            _ => Vec::new(),
        };
        let looks = self.states.get_mut::<Looks>();
        if !looks.open {
            // Nobody looks: nothing is kept.
            if looks.probe.is_some() {
                looks.let_go(&mut self.sim);
            }
            return;
        }
        match looks.view {
            View::Signal => looks.follow(&mut self.sim, &curve, self.now),
            View::Filter => {
                looks.go_on();
                if looks.is_sweeping {
                    ctx.request_repaint();
                }
            }
        }
    }

    fn spectrum(&mut self, ctx: &Context, glass: Glass) {
        if !self.states.get::<Looks>().open {
            return;
        }
        let whole = ctx.content_rect();
        let is_whole = whole.width() < WHOLE;
        let size = if is_whole {
            whole.size()
        } else {
            let room = whole.size() - vec2(64.0, 64.0);
            vec2(room.x.min(1_096.0), room.y.min(760.0))
        };
        let shown = Modal::new(Id::unique("spectrum"))
            .backdrop_color(Color32::from_black_alpha(130))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (sheet, _) = ui.allocate_exact_size(size, Sense::hover());
                glass.sheet(ui, sheet, if is_whole { 0 } else { 20 });
                let pad = if is_whole { 14.0 } else { 22.0 };
                let inside = UiBuilder::new().max_rect(sheet.shrink(pad));
                ui.scope_builder(inside, |ui| self.spectrum_sheet(ui)).inner
            });
        if shown.inner || shown.should_close() {
            self.states.get_mut::<Looks>().open = false;
        }
    }

    /// All that is on the sheet. Answers whether it is to be put away.
    fn spectrum_sheet(&mut self, ui: &mut Ui) -> bool {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 8.0;
        let mut is_done = false;
        let view = self.states.get::<Looks>().view;
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            let views = [
                (View::Signal, tr("Spectrum", "Espectro")),
                (View::Filter, tr("Bode plot", "Diagrama de Bode")),
            ];
            if let Some(chosen) = theme::segmented(ui, &views, view)
                && chosen != view
            {
                self.open_spectrum(chosen);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                is_done =
                    theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked();
            });
        });
        match view {
            View::Signal => self.a_signal(ui, t),
            View::Filter => self.a_filter(ui, t),
        }
        is_done
    }

    /// The points there are, the curves of the plotter, and what the chosen
    /// one is made of.
    fn a_signal(&mut self, ui: &mut Ui, t: Tokens) {
        let (pins, legs) = points(&self.sim);
        let mut chosen = None;
        let all = pins.into_iter().chain(legs).map(|at| {
            let name = name_of(at, &self.sim);
            (Of::Point(at), name)
        });
        let curves = self.plot().curves().enumerate().map(|(n, name)| {
            let name = format!("Plotter: {name}");
            (Of::Curve(n), name)
        });
        let all: Vec<(Of, String)> = all.chain(curves).collect();
        let looks = self.states.get_mut::<Looks>();
        few_rows(ui, "whose spectrum", |ui| {
            for (of, name) in &all {
                if theme::chip(ui, name, looks.of == Some(*of), None).clicked() {
                    chosen = Some(*of);
                }
            }
        });
        if let Some(of) = chosen {
            looks.look_at(of, &mut self.sim);
        }
        let is_curve = matches!(looks.of, Some(Of::Curve(_)));
        if !is_curve {
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let label = RichText::new(tr("Of the last", "Dos últimos"));
                ui.label(label.font(theme::regular(12.0)).color(t.ink_dim));
                let times = [(10, "10 ms"), (100, "100 ms"), (1_000, "1 s")];
                if let Some(long) = theme::segmented(ui, &times, looks.long) {
                    looks.long = long;
                    looks.spectrum = None;
                }
            });
        }
        let Some((spectrum, tones)) = &looks.spectrum else {
            let waiting = if looks.of.is_none() {
                tr(
                    "Nothing is wired on this bench yet.",
                    "Nada está ligado nesta bancada ainda.",
                )
            } else if !is_curve && !self.sim.running {
                tr("The bench is paused.", "A bancada está pausada.")
            } else {
                tr("Listening…", "Ouvindo…")
            };
            nothing(ui, t, waiting);
            return;
        };
        let pace = |value: f64| {
            if is_curve {
                // Its time goes by lines, and nobody knows how long one is.
                format!("{} {}", tr("every", "a cada"), lines(1.0 / value))
            } else {
                hertz(value)
            }
        };
        let volts = |value: f64| {
            if is_curve {
                format!("{value:.3}")
            } else {
                quantity(value, "V")
            }
        };
        let mean = format!("{} {}", tr("Average", "Média"), volts(spectrum.mean()));
        let told = match tones {
            Some(tones) => format!(
                "{} {} · {} {:.1}% · {mean}",
                "Fundamental",
                pace(tones.fundamental.hertz),
                tr("distortion", "distorção"),
                tones.distortion() * 100.0
            ),
            None if spectrum.strongest().is_empty() => {
                format!(
                    "{} · {mean}",
                    tr("Nothing in it moves", "Nada nele se move")
                )
            }
            None => format!(
                "{} · {mean}",
                tr(
                    "It does not repeat five times in that",
                    "Não se repete cinco vezes nesse tempo"
                )
            ),
        };
        ui.label(RichText::new(told).font(theme::medium(13.0)).color(t.ink));
        let rows = tones.as_ref().map_or(0, |tones| tones.harmonics.len());
        let table = if rows > 0 { 132.0 } else { 0.0 };
        let left = ui.available_size();
        let size = vec2(left.x, (left.y - table - 8.0).max(120.0));
        draw::spectrum(ui, size, spectrum, tones.as_ref(), &pace, &volts);
        if let Some(tones) = tones.as_ref().filter(|_| rows > 0) {
            ScrollArea::vertical()
                .id_salt("harmonics")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let first = (1, tones.fundamental);
                    for (times, tone) in [first].iter().chain(&tones.harmonics) {
                        let part = tone.volts / tones.fundamental.volts * 100.0;
                        let name = format!(
                            "{times:>3}×  {:<14} {:<10} {part:.1}%",
                            pace(tone.hertz),
                            volts(tone.volts)
                        );
                        ui.label(theme::figure(name, 11.5, t.ink));
                    }
                });
        }
    }

    /// Where the sine goes in and where it comes out, and how much of it does.
    fn a_filter(&mut self, ui: &mut Ui, t: Tokens) {
        let looks = self.states.get_mut::<Looks>();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let names = [tr("Goes in", "Entra em"), tr("Comes out", "Sai em")];
            for (n, name) in names.into_iter().enumerate() {
                let at = looks.ends[n].map(|at| name_of(at, &self.sim));
                let name = format!("{name}: {}", at.as_deref().unwrap_or("–"));
                if theme::chip(ui, &name, looks.picking == Some(n), None).clicked() {
                    looks.picking = (looks.picking != Some(n)).then_some(n);
                }
            }
            let [from, to] = looks.range.unwrap_or([1.0, 100_000.0]);
            let froms = [(0.1, "0.1 Hz"), (1.0, "1 Hz"), (10.0, "10 Hz")];
            let tos = [(1e3, "1 kHz"), (1e5, "100 kHz"), (1e6, "1 MHz")];
            let from = theme::segmented(ui, &froms, from).unwrap_or(from);
            let to = theme::segmented(ui, &tos, to).unwrap_or(to);
            looks.range = Some([from, to]);
            let can = looks.ends.iter().all(Option::is_some) && !looks.is_sweeping;
            ui.add_enabled_ui(can, |ui| {
                if theme::main_word(ui, tr("Measure", "Medir")).clicked() {
                    looks.picking = None;
                    looks.measure(&self.sim);
                }
            });
        });
        if let Some(end) = looks.picking {
            let (pins, legs) = points(&self.sim);
            few_rows(ui, "which end", |ui| {
                for at in pins.into_iter().chain(legs) {
                    let is = looks.ends[end] == Some(at);
                    if theme::chip(ui, &name_of(at, &self.sim), is, None).clicked() {
                        looks.ends[end] = Some(at);
                        looks.picking = (end == 0 && looks.ends[1].is_none()).then_some(1);
                    }
                }
            });
        }
        if let Some(wrong) = &looks.wrong {
            ui.label(
                RichText::new(wrong)
                    .font(theme::regular(12.5))
                    .color(t.danger),
            );
        }
        let Some(sweeping) = &looks.sweeping else {
            let what = tr(
                "A sine goes in at one point, from slow to fast, and what comes out at the other \
                 is measured: how much of it, and how late. The program is off meanwhile, on a \
                 bench apart.",
                "Uma senoide entra num ponto, da lenta à rápida, e mede-se o que sai no outro: \
                 quanto dela, e com que atraso. O programa fica desligado, numa bancada à parte.",
            );
            nothing(ui, t, what);
            return;
        };
        let response = sweeping.response();
        let corners = response.corners();
        let told = if looks.is_sweeping {
            let part = sweeping.progress() * 100.0;
            format!("{} {part:.0}%", tr("Measuring…", "Medindo…"))
        } else if corners.is_empty() {
            tr(
                "There is no corner in these frequencies.",
                "Não há frequência de corte nesta faixa.",
            )
            .to_owned()
        } else {
            let corners = corners.iter().map(|corner| {
                let at = corner.at;
                format!("{} ({:.0}°)", hertz(at.hertz), at.phase)
            });
            let corners = corners.collect::<Vec<_>>().join(", ");
            format!("{} {corners}", tr("Corner, at −3 dB:", "Corte, em −3 dB:"))
        };
        ui.label(RichText::new(told).font(theme::medium(13.0)).color(t.ink));
        let range = looks.range.unwrap_or([1.0, 100_000.0]);
        draw::bode(ui, ui.available_size(), response, range);
    }
}

/// So many lines of the plotter.
fn lines(count: f64) -> String {
    format!("{count:.1} {}", tr("lines", "linhas"))
}

/// Chips in as many rows as they take, of which a few show at once.
fn few_rows(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .id_salt(name)
        .max_height(88.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
                add(ui);
            });
        });
}

/// Why there is nothing to see, in the middle of where it would be.
fn nothing(ui: &mut Ui, t: Tokens, why: &str) {
    ui.add_space(ui.available_height() * 0.35);
    ui.vertical_centered(|ui| {
        ui.set_max_width(460.0);
        ui.label(
            RichText::new(why)
                .font(theme::regular(14.0))
                .color(t.ink_dim),
        );
    });
}

#[cfg(test)]
mod tests;

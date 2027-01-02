//! What too much current does to things, shown on the bench as it runs: an LED
//! that glares and goes dark, smoke, a capacitor that swells, a pin and a wire
//! that glow. For a classroom, and for who asks their system for less motion,
//! it is a mark and a color.
//!
//! It is only shown, unless the person lets parts burn: then one that took all
//! it could stops working, until another takes its place.

use eframe::egui::{
    self, Align2, Area, Color32, Context, Frame, Id, Order, Painter, Pos2, Shape, Stroke, vec2,
};
use protobench_project::{Harm, Part, Suffers};
use protobench_view::{Suffering, Thing};

use crate::{
    app::App,
    feature::{Action, Feature, Section, Sign},
    motion, store,
    text::tr,
    theme::{self, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("hurts")
    .actions(ACTIONS)
    .each_frame(App::hurts_frame);

const ACTIONS: &[Action] = &[
    Action::new(
        "burn",
        Section::Bench,
        ["Parts can burn", "Peças podem queimar"],
        "burnt broken destroy damage realistic queimada quebrar estragar realista queima",
        Sign::Drawn(flame),
        |app, _| app.let_parts_burn(!app.states.get::<Hurts>().burns),
    )
    .on(|app| app.states.get::<Hurts>().burns),
    Action::new(
        "calm",
        Section::Bench,
        ["A mark in place of smoke", "Uma marca no lugar da fumaça"],
        "calm classroom school motion heat glow burn calmo sala aula escola movimento calor \
         brilho queima fumaca",
        Sign::Drawn(mark),
        |app, _| {
            let calm = !app.states.get::<Hurts>().is_calm();
            app.states.get_mut::<Hurts>().calm = Some(calm);
            store::save_flag(CALM, calm);
        },
    )
    .on(|app| app.states.get::<Hurts>().is_calm()),
];

/// What the settings call them.
const CALM: &str = "calm";
const BURN: &str = "burn";

/// The smoke goes by the time of the bench: it stands still when that does,
/// and is slow when that is. This many seconds are a whole number of times
/// that a puff rises, so that it goes on from one to the next.
const ROUND: f64 = 1_400.0;

/// How it is shown, and whether it does anything.
#[derive(Debug)]
struct Hurts {
    /// Whether the person chose it calm or not. Until then it is as they asked
    /// their system.
    calm: Option<bool>,
    burns: bool,
    /// Whether anything was hot when it was last drawn.
    is_hot: bool,
}

impl Default for Hurts {
    fn default() -> Self {
        Self {
            calm: store::load_flag(CALM),
            burns: store::load_flag(BURN).unwrap_or(false),
            is_hot: false,
        }
    }
}

impl Hurts {
    fn is_calm(&self) -> bool {
        self.calm.unwrap_or_else(motion::is_reduced)
    }
}

/// A flame around a point.
fn flame(painter: &Painter, middle: Pos2, ink: Color32) {
    let outline = [
        (0.5, -7.5),
        (3.4, -3.2),
        (5.0, 1.0),
        (4.0, 5.0),
        (0.0, 7.0),
        (-4.0, 5.0),
        (-5.0, 1.0),
        (-3.2, -2.0),
        (-1.6, -0.4),
    ];
    let outline = outline.map(|(x, y)| middle + vec2(x, y));
    let stroke = Stroke::new(1.4, ink);
    painter.add(Shape::closed_line(outline.to_vec(), stroke));
}

/// The mark that takes the place of what moves and shines.
fn mark(painter: &Painter, middle: Pos2, ink: Color32) {
    let corners = [(0.0, -7.0), (7.0, 5.5), (-7.0, 5.5)];
    let corners = corners.map(|(x, y)| middle + vec2(x, y));
    let stroke = Stroke::new(1.4, ink);
    painter.add(Shape::closed_line(corners.to_vec(), stroke));
    painter.line_segment([middle + vec2(0.0, -2.0), middle + vec2(0.0, 1.5)], stroke);
    painter.circle_filled(middle + vec2(0.0, 3.6), 0.9, ink);
}

impl App {
    /// Lets parts burn or not, and keeps it so. Those that did work again when
    /// they no longer may.
    fn let_parts_burn(&mut self, lets: bool) {
        self.states.get_mut::<Hurts>().burns = lets;
        store::save_flag(BURN, lets);
        self.tell(if lets {
            tr(
                "A part that takes too much for a few seconds stops working now, until you \
                 replace it.",
                "Agora a peça que passa do limite por alguns segundos para de funcionar, até \
                 você trocar.",
            )
        } else {
            tr(
                "Parts do not burn now: what would is only shown.",
                "As peças não queimam mais: o que queimaria é só mostrado.",
            )
        });
    }

    /// Hands what is hot to who draws the bench, and nothing when nothing is
    /// and nothing was.
    fn hurts_frame(&mut self, ctx: &Context) {
        let hurts = self.states.get::<Hurts>();
        let (is_calm, burns, was_hot) = (hurts.is_calm(), hurts.burns, hurts.is_hot);
        self.sim.let_burn(burns);
        let mut harms = self.sim.harms();
        if harms.is_empty() && !was_hot {
            return;
        }
        // What is in hand is not on the bench.
        let away = self.away();
        harms.retain(|harm| match harm.what {
            Suffers::Part(part) => !away.contains(&Thing::Part(part)),
            Suffers::Wire(wire) => !away.contains(&Thing::Wire(wire)),
            Suffers::Pin(_) => true,
        });
        self.states.get_mut::<Hurts>().is_hot = !harms.is_empty();
        #[allow(clippy::cast_possible_truncation)]
        let seconds = (self.sim.seconds() % ROUND) as f32;
        let suffering = Suffering {
            harms: &harms,
            is_calm,
            seconds,
        };
        let (device, queue) = (&self.gpu.device, &self.gpu.queue);
        self.renderer
            .set_harm(device, queue, &self.sim.scene, &suffering);
        self.offer_others(ctx, &harms);
    }

    /// Beside each part that burned, a button that puts another in its place.
    fn offer_others(&mut self, ctx: &Context, harms: &[Harm]) {
        let whole = self.whole_rect;
        let place = self.projection(whole);
        let mut replaced = None;
        for harm in harms.iter().filter(|harm| harm.is_burnt) {
            let Suffers::Part(part) = harm.what else {
                continue;
            };
            let top = self.sim.scene.top(Thing::Part(part));
            let Some((at, _)) = top.and_then(&place) else {
                continue;
            };
            // Beside the mark of what is wrong with it, which is over it.
            let at = at + vec2(16.0, -18.0);
            let is_in_sight = whole.shrink(EDGE).contains(at) && !self.is_covered(at);
            if !is_in_sight || self.carry.is_some() {
                continue;
            }
            let shown = Area::new(Id::unique(("another part", part)))
                .order(Order::Background)
                .fixed_pos(at)
                .pivot(Align2::LEFT_CENTER)
                .show(ctx, |ui| {
                    let t = theme::of(ui);
                    let paper = Frame::new()
                        .fill(t.surface)
                        .corner_radius(9)
                        .inner_margin(2);
                    let name = replace_it();
                    let sign = |painter: &Painter, middle: Pos2, ink| {
                        let center = Align2::CENTER_CENTER;
                        painter.text(middle, center, icon::RESTART, theme::icons(15.0), ink);
                    };
                    let button = |ui: &mut egui::Ui| {
                        theme::button_as_tall(ui, theme::FINGER, name, t.accent, sign)
                    };
                    paper.show(ui, button).inner.clicked()
                });
            if shown.inner {
                replaced = Some(part);
            }
        }
        if let Some(part) = replaced {
            self.replace_part(part);
        }
    }

    /// Puts another in the place of a part that burned.
    pub(crate) fn replace_part(&mut self, part: usize) {
        let Some(name) = self.sim.opened.project.parts.get(part).map(Part::called) else {
            return;
        };
        let said = format!(
            "{name}: {}",
            tr(
                "a new one is in its place. What burned it is still there.",
                "uma nova está no lugar. O que queimou a outra continua lá.",
            )
        );
        self.sim.replace(part);
        self.tell(&said);
    }
}

/// What the button that puts another in the place of a part says.
pub(crate) fn replace_it() -> &'static str {
    tr("Replace it", "Trocar a peça")
}

/// How far from the edge of the window a button is whole.
const EDGE: f32 = 24.0;

#[cfg(test)]
mod tests {
    use eframe::egui::{Theme, Vec2};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_contracts::Span;
    use protobench_project::{Harm, Hurt, Kind, Part, Project, Suffers, Terminal, Trouble};
    use protobench_view::{
        Camera, Frame, Look, Scene, Suffering, headless_suffering, place as place_of,
    };

    use super::*;
    use crate::{
        Opened,
        app::tests::{picture, place, window},
        sim::Sim,
    };

    const SIZE: (u32, u32) = (1200, 760);

    /// The blink example, with a capacitor beside its LED.
    fn bench() -> Scene {
        let text = include_str!("../../../examples/blink/blink.json");
        let mut project = Project::read(text).unwrap();
        project.parts.push(Part {
            id: "C1".to_owned(),
            kind: Kind::ours("electrolytic").with("farads", 1e-4),
            legs: ["c16", "c17"].map(|at| Terminal::parse(at).unwrap()).into(),
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
        project.check().unwrap();
        Scene::new(&project)
    }

    fn near(scene: &Scene) -> Camera {
        let (resistor, capacitor) = (scene.bodies[0], scene.bodies[3]);
        Camera {
            target: (resistor.min + capacitor.max) / 2.0,
            yaw: -0.3,
            pitch: 0.6,
            distance: 90.0,
        }
    }

    fn shot(
        scene: &Scene,
        (size, camera): ((u32, u32), Camera),
        look: Look,
        suffering: &Suffering<'_>,
        name: &str,
    ) -> Vec<u8> {
        let frame = Frame {
            camera: &camera,
            look,
            // The LED of the board, and the one that suffers.
            lamps: &[0.0, 0.9],
            pressed: &[],
            spins: &[],
            screens: &[],
            panels: &[],
            pictures: &[],
            focus: &[],
            hidden: &[],
        };
        let pixels = headless_suffering(scene, size, &frame, suffering).unwrap();
        if let Some(folder) = std::env::var_os("PROTOBENCH_PICTURES").filter(|_| !name.is_empty()) {
            let path = std::path::Path::new(&folder).join(name);
            let (wide, tall) = size;
            image::save_buffer(path, &pixels, wide, tall, image::ColorType::Rgba8).unwrap();
        }
        pixels
    }

    /// The light of all of a picture, from 0 to 255.
    fn light(pixels: &[u8]) -> f64 {
        let all: u64 = pixels.iter().map(|value| u64::from(*value)).sum();
        // Millions of values of a byte: a double holds the sum.
        #[allow(clippy::cast_precision_loss)]
        let mean = all as f64 / pixels.len() as f64;
        mean
    }

    fn harms(heat: f64) -> [Harm; 5] {
        let harm = |what, hurt| Harm {
            what,
            hurt,
            heat,
            is_burnt: false,
        };
        [
            harm(Suffers::Part(0), Hurt::Chars),
            harm(Suffers::Part(1), Hurt::Glares),
            harm(Suffers::Part(3), Hurt::Swells),
            harm(Suffers::Wire(3), Hurt::Glows),
            harm(Suffers::Pin(Terminal::Digital(8)), Hurt::Glows),
        ]
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn each_thing_that_takes_too_much_shows_it_by_night_and_by_day() {
        let scene = bench();
        for (look, light_of) in [(Look::Night, "night"), (Look::Day, "day")] {
            let seen = |camera, harms: &[Harm], is_calm, seconds, name: &str| {
                let suffering = Suffering {
                    harms,
                    is_calm,
                    seconds,
                };
                let name = (!name.is_empty()).then(|| format!("hurts-{name}-{light_of}.png"));
                let from = (SIZE, camera);
                shot(&scene, from, look, &suffering, &name.unwrap_or_default())
            };
            let shot = |harms: &[Harm], is_calm, seconds, name: &str| {
                seen(near(&scene), harms, is_calm, seconds, name)
            };
            let well = shot(&[], false, 0.0, "well");
            // Nothing is different on a bench where all is well.
            assert!(well == shot(&[], true, 5.0, ""));
            let hot = shot(&harms(0.35), false, 1.0, "hot");
            assert!(hot != well);
            let glares = shot(&harms(0.35)[1..2], false, 1.0, "");
            assert!(light(&glares) > light(&well), "{light_of}");
            let lost = shot(&harms(1.0), false, 1.0, "lost");
            assert!(lost != hot);
            // Smoke rises; a mark stays where it is.
            assert!(lost != shot(&harms(1.0), false, 1.4, ""));
            let calm = shot(&harms(1.0), true, 1.0, "calm");
            assert!(calm != well && calm == shot(&harms(1.0), true, 1.4, ""));
            // Each by itself changes the picture.
            let [on_it @ .., pin] = harms(1.0);
            for harm in on_it {
                let alone = shot(&[harm], false, 1.0, "");
                assert!(alone != well, "{harm:?}, {light_of}");
            }
            // The pin is on the board, a way from there.
            let board = Camera {
                target: place_of(Terminal::Digital(8)),
                ..near(&scene)
            };
            let well = seen(board, &[], false, 1.0, "");
            assert!(well != seen(board, &[pin], false, 1.0, "pin"));
            assert!(well != seen(board, &[pin], true, 1.0, "pin-calm"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_whole_bench_shows_where_it_is_at_every_width() {
        let scene = bench();
        for (wide, tall) in [(1360, 860), (1000, 760), (390, 800)] {
            #[allow(clippy::cast_precision_loss)]
            let aspect = wide as f32 / tall as f32;
            let whole = Camera::whole(aspect);
            for (is_calm, camera, kind) in [
                (false, whole, "lost"),
                (true, whole, "calm"),
                (false, whole.from_above(), "above"),
            ] {
                let from = ((wide, tall), camera);
                let suffering = Suffering {
                    harms: &harms(1.0),
                    is_calm,
                    seconds: 1.0,
                };
                let name = format!("hurts-{kind}-{wide}.png");
                let seen = shot(&scene, from, Look::Day, &suffering, &name);
                let well = shot(&scene, from, Look::Day, &Suffering::default(), "");
                assert!(seen != well);
            }
        }
    }

    const RESISTOR: usize = 0;
    const LIGHT: usize = 1;

    /// The first project with next to nothing in line with its LED, which
    /// blinks with some 60 mA.
    fn too_much() -> Opened {
        let mut opened = Opened::blink().unwrap();
        opened.project.parts[RESISTOR].kind = Kind::ours("resistor").with("ohms", 22.0);
        opened
    }

    fn heat(sim: &Sim, what: Suffers) -> f64 {
        let harms = sim.harms();
        let found = harms.iter().find(|harm| harm.what == what);
        found.map_or(0.0, |harm| harm.heat)
    }

    #[test]
    fn what_takes_too_much_is_hot_in_seconds_and_goes_on_working() {
        let mut sim = Sim::new(too_much()).unwrap();
        sim.run_for(Span::from_ms(1_000));
        let part = Suffers::Part(LIGHT);
        assert!((0.05..1.0).contains(&heat(&sim, part)), "{:?}", sim.harms());
        assert!(heat(&sim, Suffers::Pin(Terminal::Digital(8))) > 0.0);
        sim.run_for(Span::from_ms(5_000));
        // It blinks: half a second has both.
        let lit = (0..50).filter(|_| {
            sim.run_for(Span::from_ms(10));
            sim.built.current(LIGHT).abs() > 0.03
        });
        assert!((20..30).contains(&lit.count()));
        assert!(sim.harms().iter().all(|harm| !harm.is_burnt));

        let mut well = Sim::new(Opened::blink().unwrap()).unwrap();
        well.run_for(Span::from_ms(2_000));
        assert_eq!(well.harms(), []);
    }

    #[test]
    fn a_part_that_burned_stays_so_until_it_is_replaced_whatever_is_done_around_it() {
        let mut sim = Sim::new(too_much()).unwrap();
        sim.let_burn(true);
        sim.run_for(Span::from_ms(8_000));
        let is_burnt = |sim: &Sim| sim.harms().iter().any(|harm| harm.is_burnt);
        assert!(sim.built.is_burnt(LIGHT) && is_burnt(&sim));
        assert!(!sim.built.is_burnt(RESISTOR));
        let told = |sim: &Sim| {
            let all = sim.findings().iter();
            let burnt = all.filter(|it| matches!(it.trouble, Trouble::Burnt { .. }));
            let burnt: Vec<_> = burnt
                .map(|it| (it.parts.clone(), it.trouble.most()))
                .collect();
            burnt
        };
        let is = told(&sim);
        assert!(is.len() == 1 && is[0].0 == [LIGHT], "{is:?}");
        assert!(is[0].1.is_some_and(|most| most > 0.05), "{is:?}");

        // Starting over does not mend it, and neither does what was missing.
        sim.restart();
        assert!(sim.built.is_burnt(LIGHT) && is_burnt(&sim));
        assert_eq!(told(&sim), is);
        let mut mended = sim.opened.clone();
        mended.project.parts[RESISTOR].kind = Kind::ours("resistor").with("ohms", 220.0);
        sim.open(mended).unwrap();
        assert!(sim.built.is_burnt(LIGHT));
        sim.run_for(Span::from_ms(600));
        assert!(sim.built.is_burnt(LIGHT) && sim.built.current(LIGHT).abs() < 1e-6);
        // Nor is what burned it forgotten, for what it is with now.
        assert_eq!(told(&sim), is);

        // Another one works, and lasts.
        sim.replace(LIGHT);
        assert!(!is_burnt(&sim));
        assert_eq!(told(&sim), []);
        sim.run_for(Span::from_ms(4_000));
        let mut shines = (0..50).map(|_| {
            sim.run_for(Span::from_ms(10));
            sim.built.current(LIGHT).abs()
        });
        assert!(shines.any(|current| current > 5e-3));
        assert!(!sim.built.is_burnt(LIGHT));
        assert_eq!(sim.harms(), []);
    }

    #[test]
    fn when_parts_no_longer_burn_those_that_did_work_again() {
        let mut sim = Sim::new(too_much()).unwrap();
        sim.let_burn(true);
        sim.run_for(Span::from_ms(8_000));
        assert!(sim.built.is_burnt(LIGHT));
        sim.let_burn(false);
        assert!(!sim.built.is_burnt(LIGHT));
        // Another project has parts of its own, by whatever name.
        sim.let_burn(true);
        sim.run_for(Span::from_ms(8_000));
        assert!(sim.built.is_burnt(LIGHT));
        let [first, ..] = &crate::EXAMPLES;
        let other = Opened::read(first.project, |_| Ok(first.hex.to_owned())).unwrap();
        sim.open(other).unwrap();
        assert!((0..sim.opened.project.parts.len()).all(|part| !sim.built.is_burnt(part)));
    }

    #[test]
    fn what_shows_is_as_the_person_said_and_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[
            ("smoke", "calm"),
            ("sala de aula", "calm"),
            ("podem queimar", "burn"),
        ]);
        let hurts = Hurts::default();
        assert!(!hurts.is_calm() && !hurts.burns);
        store::save_flag(CALM, true);
        store::save_flag(BURN, true);
        let hurts = Hurts::default();
        assert!(hurts.is_calm() && hurts.burns);
    }

    fn act(harness: &mut Harness<'static, App>, id: &str) {
        let ctx = harness.ctx.clone();
        let action = crate::feature::action(id).unwrap();
        (action.act)(harness.state_mut(), &ctx);
        harness.run_steps(3);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_part_burns_on_the_bench_and_a_button_beside_it_puts_another() {
        for (size, name) in [
            (Vec2::new(1360.0, 860.0), "1360"),
            (Vec2::new(1000.0, 700.0), "1000"),
            (Vec2::new(390.0, 760.0), "390"),
        ] {
            for (theme, hour) in [(Theme::Light, "day"), (Theme::Dark, "night")] {
                let mut harness = window(size, theme);
                harness.run_steps(4);
                harness.state_mut().sim.open(too_much()).unwrap();
                harness.state_mut().settle();
                harness.run_steps(4);
                let replace = tr("Replace it", "Trocar a peça");
                let run = |harness: &mut Harness<'static, App>, ms| {
                    harness.state_mut().sim.run_for(Span::from_ms(ms));
                    harness.run_steps(4);
                };
                run(&mut harness, 7_000);
                // It smokes and still works, and there is nothing to replace.
                assert_eq!(harness.query_all_by_label(replace).count(), 0);
                picture(&mut harness, &format!("hurts-window-{name}-{hour}.png"));
                act(&mut harness, "calm");
                picture(
                    &mut harness,
                    &format!("hurts-window-calm-{name}-{hour}.png"),
                );
                act(&mut harness, "calm");

                act(&mut harness, "burn");
                run(&mut harness, 3_000);
                assert!(harness.state().sim.built.is_burnt(LIGHT));
                picture(
                    &mut harness,
                    &format!("hurts-window-burnt-{name}-{hour}.png"),
                );
                let button = harness.get_by_label(replace).rect();
                let part = place(&harness, Thing::Part(LIGHT), size);
                assert!(!button.contains(part) && button.height() >= 32.0);
                harness.get_by_label(replace).click();
                harness.run_steps(3);
                assert!(!harness.state().sim.built.is_burnt(LIGHT));
                assert_eq!(harness.query_all_by_label(replace).count(), 0);
                // It is kept, and the next window starts with it off.
                act(&mut harness, "burn");
            }
        }
    }
}

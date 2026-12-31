//! Pictures of what too much current does on the bench.

#[cfg(test)]
mod tests {
    use protobench_project::{Harm, Hurt, Kind, Part, Project, Suffers, Terminal};
    use protobench_view::{Camera, Frame, Look, Scene, Suffering, headless_suffering, place};

    const SIZE: (u32, u32) = (1200, 760);

    /// The blink example, with a capacitor beside its LED.
    fn bench() -> Scene {
        let text = include_str!("../../../examples/blink/blink.json");
        let mut project = Project::read(text).unwrap();
        project.parts.push(Part {
            id: "C1".to_owned(),
            kind: Kind::Electrolytic { farads: 1e-4 },
            legs: ["c16", "c17"].map(|at| Terminal::parse(at).unwrap()).into(),
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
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
                target: place(Terminal::Digital(8)),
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
}

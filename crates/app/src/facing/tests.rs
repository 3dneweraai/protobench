use std::f32::consts::{FRAC_PI_2, PI};

use protobench_view::Scene;

use super::*;

static LED: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));
static RANGER: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("distance_sensor").with("cm", 30.0));

fn holes(names: &[&str]) -> Vec<Terminal> {
    let named = names.iter().map(|name| Terminal::parse(name).unwrap());
    named.collect()
}

/// A bench with these parts and wires.
fn bench(parts: &[(Kind, &[&str])], wires: &[(&str, &str)]) -> Project {
    let mut project = Project::empty("Sides", "blink.hex");
    for (kind, legs) in parts {
        project.add_part(*kind, holes(legs));
    }
    for (from, to) in wires {
        let ends = holes(&[from, to]);
        project.add_wire(ends[0], ends[1]);
    }
    project
}

/// The side of a new part over these holes, seen from `yaw`.
fn side(
    project: &Project,
    kind: Kind,
    over: &[&str],
    yaw: f32,
    last: Option<(u8, bool)>,
) -> Option<Way> {
    let bodies: Vec<Option<Body>> = Scene::new(project).bodies.into_iter().map(Some).collect();
    let bench = Bench {
        project,
        bodies: &bodies,
        yaw,
        moving: None,
    };
    best(&bench, kind, Over::Holes(&holes(over)), last)
}

fn legs_of(way: Option<Way>) -> Vec<Terminal> {
    way.unwrap().legs
}

#[test]
fn an_led_goes_with_its_positive_leg_to_the_resistor_and_the_other_to_ground() {
    let resistor = Kind::ours("resistor").with("ohms", 220.0);
    let right = bench(
        &[(resistor, &["c8", "c12"])],
        &[("D9", "a8"), ("a13", "B-13"), ("GND", "B-5")],
    );
    let over = ["d12", "d13"];
    assert_eq!(
        legs_of(side(&right, *LED, &over, 0.0, None)),
        holes(&["d12", "d13"])
    );
    // The same circuit the other way around.
    let left = bench(
        &[(resistor, &["c13", "c17"])],
        &[("D9", "a17"), ("a12", "B-12"), ("GND", "B-5")],
    );
    assert_eq!(
        legs_of(side(&left, *LED, &over, 0.0, None)),
        holes(&["d13", "d12"])
    );
    // Whatever it was before, and with only ground known.
    let ground = bench(&[], &[("a12", "GND")]);
    assert_eq!(
        legs_of(side(&ground, *LED, &over, 0.0, Some((0, false)))),
        holes(&["d13", "d12"])
    );
    // Straight into the pins of the board, too.
    assert_eq!(
        legs_of(side(&ground, *LED, &["GND3", "D13"], 0.0, None)),
        holes(&["D13", "GND3"])
    );
    // With nothing known it goes the way it comes.
    let empty = bench(&[], &[]);
    assert_eq!(side(&empty, *LED, &over, 0.0, None).unwrap().turn, 0);
}

#[test]
fn what_is_past_two_resistors_that_do_not_agree_is_not_known() {
    let resistor = Kind::ours("resistor").with("ohms", 1_000.0);
    let divider = bench(
        &[(resistor, &["c8", "c12"]), (resistor, &["b12", "b16"])],
        &[("5V", "a8"), ("GND", "a16")],
    );
    let bodies = [None, None];
    let bench = Bench {
        project: &divider,
        bodies: &bodies,
        yaw: 0.0,
        moving: None,
    };
    let at = |name| level(&bench, Terminal::parse(name).unwrap());
    assert_eq!(at("d12"), None);
    assert_eq!(at("d8"), Some(0.5));
    assert_eq!(at("d16"), Some(-0.5));
}

#[test]
fn a_diode_goes_backwards_across_a_motor_and_forwards_anywhere_else() {
    let wires = [("5V", "b5"), ("b6", "b8")];
    let over = ["c5", "c8"];
    let alone = bench(&[], &wires);
    assert_eq!(
        legs_of(side(&alone, Kind::ours("diode"), &over, 0.0, None)),
        holes(&["c5", "c8"])
    );
    let motor = bench(&[(Kind::ours("motor"), &["a5", "a6"])], &wires);
    assert_eq!(
        legs_of(side(&motor, Kind::ours("diode"), &over, 0.0, None)),
        holes(&["c8", "c5"])
    );
}

#[test]
fn a_display_faces_the_camera_from_each_of_four_sides() {
    let empty = bench(&[], &[]);
    let over = ["a12", "a13", "a14", "a15"];
    for turn in 0..4_u8 {
        for near in [-0.3, 0.0, 0.3] {
            let yaw = f32::from(turn) * FRAC_PI_2 + near;
            let way = side(&empty, Kind::ours("lcd"), &over, yaw, None).unwrap();
            assert_eq!((way.turn, way.flip), (turn, false), "{yaw}");
            assert_eq!(way.legs, holes(&over));
            // With its legs loose, the same.
            let bench = Bench {
                project: &empty,
                bodies: &[],
                yaw,
                moving: None,
            };
            let way = best(&bench, Kind::ours("lcd"), Over::Desk, None).unwrap();
            assert_eq!((way.turn, way.legs), (turn, Vec::new()));
        }
    }
    // Its cable goes in by what the rows are.
    let wired = bench(&[], &[("GND", "b15"), ("5V", "b14")]);
    let way = side(&wired, Kind::ours("lcd"), &over, 0.0, None).unwrap();
    assert_eq!((way.turn, way.flip), (0, true));
    assert_eq!(way.legs, holes(&["a15", "a14", "a13", "a12"]));
}

#[test]
fn a_sensor_in_the_breadboard_faces_the_front_or_the_back() {
    let empty = bench(&[], &[]);
    let over = ["c12", "c13", "c14", "c15"];
    let from = |yaw| side(&empty, *RANGER, &over, yaw, None).unwrap().turn;
    assert_eq!((from(-0.32), from(PI + 0.25)), (0, 2));
}

#[test]
fn the_side_that_covers_less_wins_when_nothing_else_tells() {
    // Seen from the right both sides show as much of its front. It is deeper
    // in front, and hides what is to the left of that.
    let over = ["c20", "c21", "c22", "c23"];
    let before = bench(&[(*LED, &["a6", "a7"])], &[]);
    let way = side(&before, *RANGER, &over, FRAC_PI_2, None).unwrap();
    assert_eq!(way.turn, 2);
    let behind = bench(&[(*LED, &["e6", "e7"])], &[]);
    let way = side(&behind, *RANGER, &over, FRAC_PI_2, None).unwrap();
    assert_eq!(way.turn, 0);
}

#[test]
fn a_side_that_does_not_fit_is_never_chosen() {
    let over = ["c20", "c21", "c22", "c23"];
    // From behind it would turn its back to the front, but there is no room.
    let behind = bench(&[(*LED, &["e21", "e22"])], &[]);
    let way = side(&behind, *RANGER, &over, PI, None).unwrap();
    assert_eq!(way.turn, 0);
    let both = bench(&[(*LED, &["e21", "e22"]), (*LED, &["a21", "a22"])], &[]);
    assert_eq!(side(&both, *RANGER, &over, PI, None), None);
    let taken = bench(&[], &[("D9", "c20")]);
    assert_eq!(side(&taken, *RANGER, &over, 0.0, None), None);
    // Along a rail both legs are one point, whichever way.
    let empty = bench(&[], &[]);
    let rail = ["B+12", "B+13"];
    assert_eq!(side(&empty, *LED, &rail, 0.0, None), None);
}

#[test]
fn the_side_stays_until_another_is_clearly_better() {
    let empty = bench(&[], &[]);
    let over = ["c12", "c13", "c14", "c15"];
    for turn in [0, 2] {
        for hair in [-0.05, 0.0, 0.05] {
            let last = Some((turn, false));
            let way = side(&empty, *RANGER, &over, FRAC_PI_2 + hair, last).unwrap();
            assert_eq!(way.turn, turn, "{hair}");
        }
    }
    let way = side(&empty, *RANGER, &over, PI, Some((0, false))).unwrap();
    assert_eq!(way.turn, 2);
}

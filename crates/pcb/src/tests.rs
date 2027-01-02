//! Boards of real projects, from the circuit to the files.

use protobench_project::Project;

#[path = "../../schematic/src/kicad/bare.rs"]
mod bare;

use super::*;

const EXAMPLES: [(&str, &str); 23] = [
    ("alarm", include_str!("../../../examples/alarm/alarm.json")),
    ("blink", include_str!("../../../examples/blink/blink.json")),
    (
        "chaser",
        include_str!("../../../examples/chaser/chaser.json"),
    ),
    (
        "conveyor",
        include_str!("../../../examples/conveyor/conveyor.json"),
    ),
    (
        "crossing",
        include_str!("../../../examples/crossing/crossing.json"),
    ),
    (
        "dimmer",
        include_str!("../../../examples/dimmer/dimmer.json"),
    ),
    ("fan", include_str!("../../../examples/fan/fan.json")),
    (
        "filter",
        include_str!("../../../examples/filter/filter.json"),
    ),
    ("level", include_str!("../../../examples/level/level.json")),
    ("loose", include_str!("../../../examples/loose/loose.json")),
    (
        "melody",
        include_str!("../../../examples/melody/melody.json"),
    ),
    (
        "nightlight",
        include_str!("../../../examples/nightlight/nightlight.json"),
    ),
    (
        "parking",
        include_str!("../../../examples/parking/parking.json"),
    ),
    (
        "plotter",
        include_str!("../../../examples/plotter/plotter.json"),
    ),
    (
        "rainbow",
        include_str!("../../../examples/rainbow/rainbow.json"),
    ),
    (
        "remote",
        include_str!("../../../examples/remote/remote.json"),
    ),
    ("safe", include_str!("../../../examples/safe/safe.json")),
    (
        "stored",
        include_str!("../../../examples/stored/stored.json"),
    ),
    ("talk", include_str!("../../../examples/talk/talk.json")),
    (
        "thermometer",
        include_str!("../../../examples/thermometer/thermometer.json"),
    ),
    (
        "turntable",
        include_str!("../../../examples/turntable/turntable.json"),
    ),
    (
        "volume",
        include_str!("../../../examples/volume/volume.json"),
    ),
    (
        "weather",
        include_str!("../../../examples/weather/weather.json"),
    ),
];

fn board(name: &str) -> Board {
    let (_, text) = EXAMPLES.iter().find(|(own, _)| *own == name).unwrap();
    make(&Project::read(text).unwrap()).unwrap()
}

/// The board of every example, made at once.
fn boards() -> Vec<(&'static str, Board)> {
    let make = |(name, _): (&'static str, &str)| std::thread::spawn(move || (name, board(name)));
    let all = EXAMPLES.map(make).into_iter();
    all.map(|made| made.join().unwrap()).collect()
}

#[test]
fn every_example_is_a_board_with_all_its_connections() {
    for (name, board) in boards() {
        let (wide, high) = board.size();
        println!(
            "{name}: {wide:.1} x {high:.1} mm, {} holes",
            board.vias.len()
        );
        assert_eq!(open(&board), [], "{name}");
        assert_eq!(board.open, [], "{name}");
        assert_eq!(problems(&board), Vec::<String>::new(), "{name}");
        assert!(board.gerbers().is_some(), "{name}");
        // More than this is paid as another kind of board.
        assert!(wide <= 100.0 && high <= 100.0, "{name}: {wide} x {high}");
    }
}

#[test]
fn a_board_is_made_the_same_every_time() {
    let [one, other] = ["fan"; 2].map(|name| board(name).files());
    assert!(one == other, "the files of a board changed");
}

/// KiCad reads no board where the name of a net is told in two ways.
#[test]
fn a_net_has_one_name_all_over_the_board_of_kicad() {
    use protobench_schematic::kicad::Sx;

    for (name, board) in boards() {
        let files = board.files();
        let file = files.iter().find(|file| file.name.ends_with(".kicad_pcb"));
        let text = std::str::from_utf8(&file.unwrap().bytes).unwrap();
        let all = Sx::read(text).unwrap();
        let told = |net: &Sx| {
            (
                net.text(1).unwrap().to_owned(),
                net.text(2).unwrap().to_owned(),
            )
        };
        let nets: Vec<(String, String)> = all.all("net").map(told).collect();
        let pads = all.all("footprint").flat_map(|own| own.all("pad"));
        let on: Vec<(String, String)> = pads.filter_map(|pad| pad.get("net")).map(told).collect();
        assert!(on.len() > 30, "{name}");
        for net in on {
            assert!(nets.contains(&net), "{name}: {net:?}");
        }
    }
}

#[test]
#[ignore = "writes the boards for `scripts/board-check.sh`"]
fn every_board_is_written_for_kicad_to_open() {
    let to = std::env::var_os("BOARD_OUT").expect("BOARD_OUT is the folder they go to");
    for (name, board) in boards() {
        let folder = std::path::Path::new(&to).join(name);
        let gerbers = board.gerbers().unwrap_or_default().into_iter();
        let gerbers = gerbers.map(|file| Packed {
            name: format!("gerbers/{}", file.name),
            ..file
        });
        for file in board.files().into_iter().chain(gerbers) {
            let path = folder.join(file.name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file.bytes).unwrap();
        }
    }
}

#[test]
fn a_net_that_is_left_open_is_told_by_its_two_pads() {
    let good = board("blink");
    assert_eq!(open(&good), []);
    assert!(good.gerbers().is_some());
    for net in 0..good.nets.len() {
        let mut board = good.clone();
        let before = board.tracks.len();
        board.tracks.retain(|track| track.net != net);
        if board.tracks.len() == before {
            continue;
        }
        let found = open(&board);
        assert_ne!(found, [], "{} is not missed", board.nets[net]);
        assert!(found.iter().all(|open| open.net == good.nets[net]));
        // Nothing of it goes to a factory.
        board.open = found;
        assert_eq!(board.gerbers(), None);
        let names: Vec<String> = board.files().into_iter().map(|file| file.name).collect();
        let is_for_a_factory =
            |name: &String| name.contains("gerbers") || name.ends_with("jlcpcb.csv");
        assert!(!names.iter().any(is_for_a_factory), "{names:?}");
        assert!(
            names
                .iter()
                .any(|name| name.starts_with("kicad/") && name.ends_with(".kicad_pcb")),
            "{names:?}"
        );
        let read = board.files().remove(0);
        let read = String::from_utf8(read.bytes).unwrap();
        assert!(read.contains("NOT DONE"), "{read}");
        assert!(read.contains(&board.open[0].net), "{read}");
    }
}

#[test]
fn copper_that_is_too_near_or_out_of_the_board_is_a_problem() {
    let good = board("blink");
    assert_eq!(problems(&good), Vec::<String>::new());
    // A track over another net, one at the edge, and a hole beside a hole.
    let mut over = good.clone();
    let track = over.tracks[0];
    over.tracks[0].net = (track.net + 1) % over.nets.len();
    assert_ne!(problems(&over), Vec::<String>::new());
    let mut edge = good.clone();
    edge.tracks[0].to = edge.area.to;
    assert!(problems(&edge).iter().any(|p| p.ends_with("at the edge")));
    let mut holes = good.clone();
    let at = At::new(good.placed[1].spot.at.x + MM / 2, good.placed[1].spot.at.y);
    holes.vias.push(Via { net: 0, at });
    assert!(
        problems(&holes)
            .iter()
            .any(|p| p.contains("the hole of pad"))
    );
    // A pad with next to no copper around its hole, as the closest of the
    // footprints of an RGB LED has.
    let mut thin = good;
    let pad = &mut thin.placed[1].footprint.pads[0];
    pad.size.x = pad.hole.x + 1_700;
    let found = problems(&thin);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].ends_with("has 0.085 mm around its hole"),
        "{found:?}"
    );
}

/// Its headers would be over nothing on a Nano.
#[test]
fn no_board_is_made_for_what_is_not_on_an_uno() {
    let (_, blink) = EXAMPLES.iter().find(|(name, _)| *name == "blink").unwrap();
    let mut project = Project::read(blink).unwrap();
    // The button alone, which is beside a Nano and not under it.
    project.parts.drain(..2);
    project.wires.clear();
    assert!(make(&project).is_some());
    project.board = protobench_project::Board::named("nano").unwrap();
    assert_eq!(project.check(), Ok(()));
    assert!(make(&project).is_none());
}

/// Parts of somebody who drew none of them for KiCad.
#[test]
fn a_board_is_made_with_parts_nobody_drew_for_kicad() {
    for name in ["fan", "crossing", "chaser", "alarm", "conveyor", "stored"] {
        let (_, text) = EXAMPLES.iter().find(|(own, _)| *own == name).unwrap();
        let project = bare::bare(&Project::read(text).unwrap());
        let board = make(&project).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(open(&board), [], "{name}");
        assert_eq!(problems(&board), Vec::<String>::new(), "{name}");
        assert!(board.gerbers().is_some(), "{name}");
    }
    assert!(bare::all().count() > 30);
}

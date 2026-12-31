use eframe::egui::{Key, Theme};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_contracts::Span;
use protobench_project::Project;

use super::*;
use crate::{
    EXAMPLES, Opened,
    app::tests::{at, drag, picture, window},
};

/// The bench of an example, by the name of its program.
fn example(name: &str) -> Opened {
    let name = format!("{name}.hex");
    let found = EXAMPLES.iter().find(|e| e.firmware == name).unwrap();
    let project = Project::read(found.project).unwrap();
    let program = Opened::program_called(&project.firmware).unwrap();
    Opened { project, program }
}

fn pin(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

/// A scope on these points of an example, after so many milliseconds.
fn watched(name: &str, points: &[&str], ms: u64) -> (Sim, Scope) {
    let mut sim = Sim::new(example(name)).unwrap();
    let points: Vec<Terminal> = points.iter().map(|name| pin(name)).collect();
    sim.watch(&points);
    sim.run_for(Span::from_ms(ms));
    let mut scope = Scope::default();
    scope.reads(&sim, 0.0);
    (sim, scope)
}

#[test]
fn the_oscilloscope_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("osciloscópio", "scope"),
        ("osciloscopio", "scope"),
        ("oscilloscope", "scope"),
        ("osclscp", "scope"),
        ("abrir o osciloscópio", "scope"),
    ]);
}

/// `OCR1A` is a quarter of what the converter reads of a knob at 0.3, and
/// Timer 1 goes up and down in 510 of 4 µs.
#[test]
fn the_pwm_of_a_dimmer_reads_as_its_program_sets_it() {
    let (sim, mut scope) = watched("dimmer", &["D9", "A0"], 200);
    scope.set_itself(&sim);
    assert_eq!(scope.trigger, Some((pin("D9"), true)));
    // Four turns of 2 ms, on ten divisions.
    assert_eq!(BASES[scope.base], 1_000_000_000);
    scope.follows(&sim);
    assert_eq!(scope.state, State::Triggered);
    let wire = &scope.read.lines[0].wire;
    assert!(wire.is_high(unsigned(scope.zero)) && !wire.was_high(unsigned(scope.zero)));
    let tally = Tally::of(wire.between(unsigned(scope.start), scope.read.until));
    let hertz = tally.hertz().unwrap();
    assert!((hertz - 16e6 / 64.0 / 510.0).abs() < 1e-3, "{hertz}");
    let duty = tally.duty().unwrap() * 255.0;
    assert!((duty - 76.0).abs() < 0.01, "{duty}");

    scope.measures(&sim, 1.0);
    let [rate, duty, high, low, top] = &scope.figures.1[0];
    assert_eq!((&**rate, &**duty, &**high), ("490.2 Hz", "29.8%", "608 µs"));
    assert_eq!(&**low, "0 V");
    assert!(top.starts_with("4.") || top.starts_with("5.0"), "{top}");
    // The knob is still, and no logic level.
    assert!(scope.read.lines[0].is_logic && !scope.read.lines[1].is_logic);
    let [rate, _, _, low, top] = &scope.figures.1[1];
    assert_eq!((&**rate, &**low, &**top), ("—", "1.50 V", "1.50 V"));
}

/// Timer 1 counts 2000 half microseconds, and the program asks for 500 mV of
/// 5 V: 100 µs of each millisecond, to the cycle. Then for what the knob says.
#[test]
fn a_filter_reads_a_thousand_times_a_second_and_its_capacitor_the_average() {
    let (mut sim, mut scope) = watched("filter", &["D9", "A1"], 590);
    let read = |sim: &mut Sim, scope: &mut Scope, now: f64| {
        scope.stale = true;
        scope.reads(sim, now);
        let until = scope.read.until;
        let wire = &scope.read.lines[0].wire;
        let tally = Tally::of(wire.between(until - 100_000_000_000, until));
        let (low, high) = sim.channels[1]
            .trace
            .swing(until - 2_000_000_000, until)
            .unwrap();
        (tally, f32::midpoint(low, high), high - low)
    };
    let (tally, volts, ripple) = read(&mut sim, &mut scope, 1.0);
    let turn = 1_000_000_000;
    assert_eq!((tally.turns.shortest, tally.turns.longest), (turn, turn));
    assert_eq!(
        (tally.high.shortest, tally.high.longest),
        (turn / 10, turn / 10)
    );
    assert!(
        (volts - 0.5).abs() < 0.03 && ripple < 0.02,
        "{volts} {ripple}"
    );

    // Up at 0.6 s, and there after six times 10 kΩ × 10 µF.
    sim.run_for(Span::from_ms(600));
    let (tally, volts, _) = read(&mut sim, &mut scope, 2.0);
    assert_eq!(tally.high.shortest, tally.high.longest);
    let asked = tally.duty().unwrap() * 5.0;
    assert!((asked - 4.0).abs() < 0.01, "{asked}");
    assert!((3.9..4.0).contains(&volts), "{volts}");
    // As drawn: a curve, and not a logic level.
    assert!(scope.read.lines[0].is_logic && !scope.read.lines[1].is_logic);
}

#[test]
fn one_trigger_holds_the_first_edge_after_it_was_asked_for() {
    let (mut sim, mut scope) = watched("dimmer", &["D9"], 100);
    scope.base = 10;
    scope.trigger = Some((pin("D9"), false));
    let asked = sim.built.bench.now().as_ps();
    scope.armed = Some(asked);
    scope.follows(&sim);
    assert_eq!(scope.state, State::Waiting);
    sim.run_for(Span::from_ms(20));
    scope.stale = true;
    scope.reads(&sim, 1.0);
    scope.follows(&sim);
    assert_eq!((scope.state, scope.held), (State::Held, true));
    let edge = unsigned(scope.zero);
    assert_eq!(scope.read.lines[0].wire.next(false, asked), Some(edge));
    // Zooming keeps the trigger where it is on the screen.
    let part = |scope: &Scope| secs(scope.zero - scope.start) / secs(signed(scope.span()));
    let before = part(&scope);
    scope.zoom(3, None);
    assert!((part(&scope) - before).abs() < 1e-6);
}

#[test]
fn with_no_edge_to_start_at_it_rolls() {
    let (sim, mut scope) = watched("dimmer", &["D9", "A0"], 400);
    scope.trigger = Some((pin("A0"), true));
    scope.follows(&sim);
    assert_eq!(scope.state, State::Rolling);
    assert_eq!(scope.start + signed(scope.span()), signed(scope.read.until));
}

/// The channel a point is on.
fn channel(app: &App, at: &str) -> usize {
    let mut channels = app.sim.channels.iter();
    channels.position(|c| c.at == pin(at)).unwrap()
}

/// A window with the scope of an example open, by its button.
fn opened(name: &str, size: Vec2, theme: Theme) -> Harness<'static, App> {
    let mut harness = window(size, theme);
    harness.run_steps(2);
    let app = harness.state_mut();
    app.turn_to(example(name).project);
    app.see_all();
    harness.run_steps(2);
    let button = tr("Oscilloscope (O)", "Osciloscópio (O)");
    harness.get_by_label(button).click();
    harness.run_steps(24);
    assert!(harness.state().scope.open);
    harness
}

/// The scope of the dimmer in a window of this size, by day and by night.
fn shows(size: Vec2, name: &str) {
    for (theme, time) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
        let mut harness = opened("dimmer", size, theme);
        picture(&mut harness, &format!("scope-{name}-{time}.png"));
        let app = harness.state();
        assert_eq!(app.scope.state, State::Triggered);
        assert_eq!(app.scope.figures.1[channel(app, "D9")][0], "490.2 Hz");
        let whole = Rect::from_min_size(Pos2::ZERO, size);
        assert!(app.panels.iter().all(|panel| whole.contains_rect(*panel)));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_scope_shows_what_a_pin_does() {
    shows(vec2(1360.0, 860.0), "1360");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_scope_fits_a_smaller_window() {
    shows(vec2(1000.0, 760.0), "1000");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_scope_fits_a_phone() {
    shows(vec2(390.0, 760.0), "390");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_hand_holds_moves_and_measures_the_picture() {
    let size = vec2(1360.0, 860.0);
    let mut harness = opened("dimmer", size, Theme::Dark);
    let screen = harness.get_by_label(tr("Traces", "Traços")).rect();
    let hold = tr("Hold the picture", "Parar a imagem");
    harness.get_by_label(hold).click();
    harness.run_steps(2);
    assert_eq!(harness.state().scope.state, State::Held);
    let start = harness.state().scope.start;
    harness.run_steps(10);
    assert_eq!(harness.state().scope.start, start);

    // The cursors, each dragged to an edge, tell one turn of the PWM.
    harness.get_by_label(tr("Cursors", "Cursores")).click();
    harness.run_steps(2);
    let place = |harness: &Harness<'static, App>, at: i64| {
        let scope = &harness.state().scope;
        let part = secs(at - scope.start) / secs(signed(scope.span()));
        #[allow(clippy::cast_possible_truncation)]
        let x = screen.left() + screen.width() * part as f32;
        pos2(x, screen.center().y)
    };
    let scope = &harness.state().scope;
    let wire = &scope.read.lines[channel(harness.state(), "D9")].wire;
    let edges = wire.between(unsigned(start), u64::MAX);
    let rises: Vec<i64> = edges
        .iter()
        .filter(|e| e.up)
        .map(|e| signed(e.at))
        .collect();
    for n in 0..2 {
        let scope = &harness.state().scope;
        let from = scope.zero + scope.cursors.unwrap()[n];
        let (from, to) = (place(&harness, from), place(&harness, rises[n + 1]));
        drag(&mut harness, from, to + vec2(3.0, 0.0));
        harness.drop_at(to + vec2(3.0, 0.0));
        harness.run_steps(2);
    }
    let cursors = harness.state().scope.cursors.unwrap();
    // 510 of 4 µs.
    assert_eq!(cursors[1] - cursors[0], 2_040_000_000);
    picture(&mut harness, "scope-cursors.png");

    // Away from them, a drag slides the picture.
    let from = place(&harness, rises[1]) + vec2(-40.0, 0.0);
    let to = from - vec2(60.0, 0.0);
    drag(&mut harness, from, to);
    harness.drop_at(to);
    harness.run_steps(2);
    let moved = harness.state().scope.start - start;
    assert!(moved > 0, "{moved}");

    harness.get_by_label(tr("Go on", "Continuar")).click();
    harness.run_steps(30);
    assert_ne!(harness.state().scope.state, State::Held);
    // The key that opened it closes it.
    harness.key_press(Key::O);
    harness.run_steps(2);
    assert!(!harness.state().scope.open);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_point_is_picked_on_the_bench() {
    let size = vec2(1360.0, 860.0);
    let mut harness = opened("dimmer", size, Theme::Light);
    let before = harness.state().sim.channels.len();
    harness
        .get_by_label(tr("Add a point", "Adicionar um ponto"))
        .click();
    harness.run_steps(3);
    picture(&mut harness, "scope-points.png");
    let name = tr("Point at it on the bench", "Apontar na bancada");
    harness.get_by_label(name).click();
    harness.run_steps(3);
    assert_eq!(harness.state().scope.picking, Some(before));
    // Escape gives up; and then the hole between the resistor and the LED.
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    assert_eq!(harness.state().scope.picking, None);
    harness.state_mut().scope.picking = Some(before);
    harness.run_steps(1);
    let hole = at(&harness, "b14", size);
    harness.hover_at(hole);
    harness.run_steps(1);
    harness.drag_at(hole);
    harness.run_steps(1);
    harness.drop_at(hole);
    harness.run_steps(24);
    let app = harness.state();
    assert_eq!(app.sim.channels.last().unwrap().at, pin("b14"));
    assert_eq!((app.scope.picking, app.asked), (None, None));
    picture(&mut harness, "scope-picked.png");
}

/// The scope of an example with a bus chosen in it, from power-on.
fn heard(name: &str, protocol: Protocol, ms: u64) -> (Sim, Scope) {
    let mut sim = Sim::new(example(name)).unwrap();
    let mut scope = Scope::default();
    scope.listen(&mut sim, Some(protocol));
    sim.run_for(Span::from_ms(ms));
    scope.reads(&sim, 0.0);
    (sim, scope)
}

/// What a bus said, each talk or line on a row.
fn told(scope: &Scope) -> Vec<&str> {
    scope.read.rows.iter().map(|row| &*row.text).collect()
}

#[test]
fn the_serial_port_of_a_board_is_read_off_its_pins_both_ways() {
    let (mut sim, mut scope) = heard("talk", Protocol::Uart, 100);
    let points: Vec<Terminal> = sim.channels.iter().map(|c| c.at).collect();
    assert_eq!(points, [pin("D1"), pin("D0")]);
    assert_eq!(told(&scope), [r#""Hello. Type on, off or knob.\n""#]);
    sim.type_line("on");
    sim.run_for(Span::from_ms(100));
    scope.stale = true;
    scope.reads(&sim, 1.0);
    assert_eq!(told(&scope)[1..], [r#""on\n""#, r#""The light is on.\n""#]);
    assert_eq!(scope.read.rows[1].lane, 1);
    // As the program sets it, and as it is found with nobody to ask: 103 of
    // 16 cycles are a little more than 9600 a second.
    assert_eq!(scope.read.baud, Some(9600.0));
    assert_eq!(decode::baud(&scope.read.lines[0].wire), Some(9600.0));
    // At the wrong rate it is no text.
    scope.bus.as_mut().unwrap().baud = Some(4800.0);
    scope.stale = true;
    scope.reads(&sim, 2.0);
    assert!(!told(&scope).contains(&r#""on\n""#));
}

/// The bytes of a talk on I²C, after its address.
fn bytes(talk: &str) -> Vec<u8> {
    let bytes = talk.split(' ').filter(|word| word.len() == 2);
    bytes
        .filter_map(|b| u8::from_str_radix(b, 16).ok())
        .collect()
}

/// What is read off the wires is what the display shows: the adapter on its
/// back hands it half a byte each time the line E falls.
#[test]
fn i2c_to_a_display_says_the_letters_it_shows() {
    let (sim, scope) = heard("thermometer", Protocol::I2c, 600);
    let talks = told(&scope);
    assert!(talks.len() > 3, "{talks:?}");
    let whole = &talks[..talks.len() - 1];
    assert!(
        whole
            .iter()
            .all(|talk| talk.starts_with("S 0x27 W ") && talk.ends_with(" P"))
    );
    assert!(!whole.iter().any(|talk| talk.contains("NAK")));
    let sent: Vec<u8> = whole.iter().flat_map(|talk| bytes(talk)).collect();
    let falls = sent.windows(2).filter(|w| w[0] & 4 != 0 && w[1] & 4 == 0);
    let halves: Vec<u8> = falls.filter(|w| w[0] & 1 != 0).map(|w| w[0] >> 4).collect();
    let (halves, _) = halves.as_chunks::<2>();
    let letters = halves.iter().map(|[up, low]| char::from(up << 4 | low));
    let letters: String = letters.collect();
    let lcd = sim.opened.project.parts.iter().position(|p| p.id == "LCD1");
    let lines = sim.built.screen(lcd.unwrap()).unwrap().lines();
    // Its own degree sign has no letter.
    assert!(lines[0].contains("23.0°C"), "{lines:?}");
    assert!(letters.contains("23.0\u{df}C"), "{letters:?}");
}

#[test]
fn i2c_to_a_display_of_dots_is_read_at_its_address() {
    let (sim, scope) = heard("plotter", Protocol::I2c, 120);
    let talks = told(&scope);
    let whole = &talks[..talks.len() - 1];
    assert!(whole.len() > 2 && whole.iter().all(|talk| talk.starts_with("S 0x3C W ")));
    // Commands after a zero, and the picture after 0x40.
    assert!(bytes(whole[0])[0] == 0x00 && whole.iter().any(|talk| bytes(talk)[0] == 0x40));
    assert!(!whole.iter().any(|talk| talk.contains("NAK")));
    assert_eq!(sim.channels.len(), 2);
}

/// A light that runs from end to end: a bit further each byte.
#[test]
fn spi_to_a_shift_register_says_which_light_is_on() {
    let (sim, scope) = heard("chaser", Protocol::Spi, 900);
    let points: Vec<Terminal> = sim.channels.iter().map(|c| c.at).collect();
    assert_eq!(points, [pin("D13"), pin("D11"), pin("D10")]);
    let bytes = [
        "01", "02", "04", "08", "10", "20", "40", "80", "40", "20", "10", "08",
    ];
    assert_eq!(told(&scope), bytes);
    // At 4 MHz a byte takes 2 µs.
    let row = &scope.read.rows[3];
    assert!(
        (1_700_000..=2_100_000).contains(&(row.to - row.from)),
        "{row:?}"
    );
}

/// Chooses a bus in the window, and waits for something said on it.
fn chooses(harness: &mut Harness<'static, App>, protocol: &str, name: &str) {
    harness.get_by_label(protocol).click();
    harness.run_steps(2);
    harness.state_mut().sim.run_for(Span::from_ms(700));
    harness.run_steps(3);
    let app = harness.state();
    assert!(!app.scope.read.rows.is_empty(), "{name}");
    let (start, span) = (app.scope.start, signed(app.scope.span()));
    let is_shown = |item: &Item| (start..start + span).contains(&signed(item.from));
    assert!(app.scope.read.items.iter().any(is_shown), "{name}");
    picture(harness, name);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_bus_is_read_under_its_traces() {
    let mut harness = opened("thermometer", vec2(1360.0, 860.0), Theme::Light);
    chooses(&mut harness, "I²C", "scope-i2c-day.png");
    // A click on a talk goes to it, and holds.
    let rows = harness.state().scope.read.rows.clone();
    let shows = |row: &&Row| harness.query_all_by_label(&row.text).next().is_some();
    let first = rows.iter().rfind(shows).unwrap().clone();
    harness
        .get_all_by_label(&first.text)
        .last()
        .unwrap()
        .click();
    harness.run_steps(3);
    let scope = &harness.state().scope;
    assert_eq!((scope.state, scope.zero), (State::Held, signed(first.from)));
    assert!(scope.start + signed(scope.span()) >= signed(first.to));
    picture(&mut harness, "scope-i2c-held.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_byte_a_shift_register_gets_is_read_by_night() {
    let mut harness = opened("chaser", vec2(1360.0, 860.0), Theme::Dark);
    chooses(&mut harness, "SPI", "scope-spi-night.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_a_board_says_is_read_on_a_phone() {
    let mut harness = opened("talk", vec2(390.0, 760.0), Theme::Dark);
    harness.get_by_label("UART").click();
    harness.run_steps(2);
    harness.state_mut().sim.type_line("on");
    harness.run_steps(8);
    chooses(&mut harness, "UART", "scope-uart-phone.png");
}

#[test]
fn on_a_nano_the_pins_in_use_are_offered_though_no_wire_ends_in_them() {
    let sim = crate::explain::tests::on_a_nano();
    let project = &sim.opened.project;
    let (pins, legs) = points(&sim);
    assert_eq!(pins, [pin("D2"), pin("D8")]);
    // A leg in the column of a pin is that pin, and is not offered twice.
    let is_on_pin = |leg: &Terminal| project.board.pin_by(*leg).is_some();
    assert!(!legs.iter().any(is_on_pin), "{legs:?}");
    assert!(!legs.is_empty());
}

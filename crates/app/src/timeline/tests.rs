use eframe::egui::{self, Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

use super::*;
use crate::app::tests::{drag, picture, window};

#[test]
fn the_line_of_the_run_is_found_by_its_words() {
    use crate::palette::tests::finds;
    finds(&[
        ("rewind", "timeline"),
        ("linha do tempo", "timeline"),
        ("voltar no tempo", "timeline"),
        ("onde o problema comecou", "first problem"),
    ]);
}

#[test]
fn a_place_of_the_line_is_a_whole_millisecond_or_the_end() {
    let at = |us: u64| Time::ZERO + Span::from_us(us);
    let past = Past {
        from: at(0),
        now: at(0),
        to: at(2_400),
        is_behind: true,
        dropped: 0,
        states: 1,
        bytes: 0,
        most: 0,
        taken: 0,
    };
    assert_eq!(instant(0.001_3, &past), at(1_000));
    assert_eq!(instant(-1.0, &past), at(0));
    assert_eq!(instant(0.002_3, &past), at(2_400));
    assert_eq!(instant(9.0, &past), at(2_400));
}

#[test]
fn memory_is_said_as_people_read_it() {
    assert_eq!(megabytes(0), "0 kB");
    assert_eq!(megabytes(12_345), "13 kB");
    assert_eq!(megabytes(1_440_000), "1.4 MB");
    assert_eq!(megabytes(MOST), "64.0 MB");
}

/// Turns the recording on where the window has the button for it.
fn record_in(harness: &mut Harness<'static, App>) {
    let name = tr(
        "Record the run, to go back in it",
        "Gravar a execução, para voltar no tempo",
    );
    let in_panel = tr("Record the run", "Gravar a execução");
    if harness.query_by_label(in_panel).is_some() {
        harness.get_by_label(in_panel).click();
        harness.run_steps(3);
        return;
    }
    if harness.query_by_label(name).is_none() {
        let more = tr(
            "More: what shows and is heard",
            "Mais: o que aparece e se ouve",
        );
        harness.get_by_label(more).click();
        harness.run_steps(3);
    }
    harness.get_by_label(name).click();
    harness.run_steps(3);
    // What was opened to get to it is put away.
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn dragging_along_the_run_takes_the_bench_back_and_it_goes_on_from_there() {
    for size in [vec2(1360.0, 860.0), vec2(1024.0, 700.0), vec2(390.0, 760.0)] {
        let mut harness = window(size, egui::Theme::Dark);
        harness.run_steps(4);
        record_in(&mut harness);
        assert!(harness.state().sim.remembers().is_some());
        harness.run_steps(90);
        let name = tr("Instant of the run", "Instante da execução");
        picture(&mut harness, &format!("timeline-{}.png", size.x));
        let end = harness.state().sim.past().unwrap().to;
        assert!(seconds(end) > 1.0, "{end:?}");

        // From its end to a third of the way.
        let line = harness.get_by_label(name).rect();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
        assert!(screen.contains_rect(line), "{line:?}");
        let from = line.right_center() - vec2(4.0, 0.0);
        let to = line.left_center() + vec2(line.width() / 3.0, 0.0);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(3);
        picture(&mut harness, &format!("timeline-back-{}.png", size.x));
        let sim = &harness.state().sim;
        let past = sim.past().unwrap();
        assert!(sim.is_back() && !sim.running);
        assert!(past.to >= end);
        let share = (seconds(past.now) - seconds(past.from)) / seconds(past.to);
        assert!((0.2..0.45).contains(&share), "{share}");
        // The bench is the one of that instant, and stays there.
        let now = past.now;
        harness.run_steps(10);
        assert_eq!(harness.state().sim.past().unwrap().now, now);

        // All of its buttons are on the screen.
        let end = tr(
            "Back to the end of the run",
            "Voltar para o fim da execução",
        );
        let on = tr("Go on from here", "Seguir daqui");
        for name in [end, on] {
            let button = harness.get_by_label(name).rect();
            assert!(screen.contains_rect(button), "{name}: {button:?}");
        }
        harness.get_by_label(end).click();
        harness.run_steps(3);
        let sim = &harness.state().sim;
        assert!(!sim.is_back() && sim.past().unwrap().now == past.to);

        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(3);
        harness.get_by_label(on).click();
        harness.run_steps(6);
        let sim = &harness.state().sim;
        assert!(sim.running && !sim.is_back());
        assert!(sim.past().unwrap().to < past.to);
        assert!(harness.state().said.is_some());

        // Without it there is no line, and nothing is kept.
        let stop = tr(
            "Stop recording, and forget it",
            "Parar de gravar, e esquecer a gravação",
        );
        harness.get_by_label(stop).click();
        harness.run_steps(3);
        assert!(harness.query_by_label(name).is_none());
        assert!(harness.state().sim.past().is_none());
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_line_is_under_the_instruments_and_over_none_of_them() {
    for size in [vec2(1360.0, 860.0), vec2(390.0, 760.0)] {
        let mut harness = window(size, egui::Theme::Light);
        harness.run_steps(4);
        harness.state_mut().toggle_recording();
        harness.state_mut().talk.open = true;
        harness.run_steps(10);
        picture(&mut harness, &format!("timeline-monitor-{}.png", size.x));
        let line = tr("Instant of the run", "Instante da execução");
        let line = harness.get_by_label(line).rect();
        let monitor = harness.get_by_label(tr("Clear", "Limpar")).rect();
        assert!(monitor.bottom() < line.top(), "{monitor:?} {line:?}");
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_mark_takes_the_bench_to_where_the_problem_began() {
    use protobench_project::Kind;
    for (size, theme) in [
        (vec2(1360.0, 860.0), egui::Theme::Light),
        (vec2(1024.0, 700.0), egui::Theme::Dark),
        (vec2(390.0, 760.0), egui::Theme::Dark),
    ] {
        let mut harness = window(size, theme);
        harness.run_steps(4);
        let mut opened = harness.state().sim.opened.clone();
        for part in &mut opened.project.parts {
            if matches!(part.kind, Kind::Resistor { .. }) {
                part.kind = Kind::Resistor { ohms: 10.0 };
            }
        }
        harness.state_mut().exchange(opened);
        harness.state_mut().record();
        harness.run_steps(120);
        let sim = &harness.state().sim;
        let (at, finding) = sim.marks().last().unwrap();
        let words = finding.words(&sim.opened.project, tr, Part::called);
        let label = format!("{:.3} s: {}", seconds(at), words.what);
        assert!(at < sim.past().unwrap().to);
        picture(&mut harness, &format!("timeline-mark-{}.png", size.x));
        let mark = harness.get_by_label(&label).rect();
        let line = tr("Instant of the run", "Instante da execução");
        let line = harness.get_by_label(line).rect();
        assert!(line.expand(MARK).contains_rect(mark), "{mark:?} {line:?}");
        harness.get_by_label(&label).click();
        harness.run_steps(3);
        let sim = &harness.state().sim;
        assert!(sim.is_back());
        assert_eq!(sim.past().unwrap().now, at);

        // A drag that begins on it is of the line.
        let from = harness.get_by_label(&label).rect().center();
        let to = egui::pos2(line.right() - 30.0, line.center().y);
        drag(&mut harness, from, to);
        harness.drop_at(to);
        harness.run_steps(3);
        assert!(harness.state().sim.past().unwrap().now > at);
    }
}

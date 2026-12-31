use eframe::egui::{Key, Theme, Vec2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_contracts::Span;
use protobench_project::{Deed, Wish};

use super::*;
use crate::{
    Opened,
    app::tests::{picture, window},
    sim::Sim,
};

const LIGHT: usize = 1;
const MOST: Option<usize> = Some(16_000_000);

/// The blink, with a program that lights D8 for half a second and then never
/// again.
fn once() -> Opened {
    // sbi DDRB, 0; sbi PORTB, 0; ldi r20, 40; around 12.3 ms, as many times;
    // sbi PINB, 0; and around itself for ever.
    let program = vec![
        0x9a20, 0x9a28, 0xe248, 0x952a, 0xf7f1, 0x953a, 0xf7e1, 0x954a, 0xf7d1, 0x9a18, 0xcfff,
    ];
    Opened {
        program,
        ..Opened::blink().unwrap()
    }
}

fn wish(deed: Deed) -> Wish {
    Wish {
        part: LIGHT,
        deed,
        when: None,
    }
}

fn find(sim: &mut Sim, deed: Deed) -> Since {
    sim.recall_the_last_seconds();
    let answer = sim.why(wish(deed)).unwrap();
    let mut search = sim.built.search(answer.sought().unwrap());
    Since::find(&mut sim.built, &answer, &mut search, LONG).unwrap()
}

fn ms(at: Time) -> u64 {
    (at - Time::ZERO).as_ps() / 1_000_000_000
}

const LONG: Duration = Duration::from_secs(600);

#[test]
fn when_a_light_went_off_is_found_however_long_ago() {
    let mut sim = Sim::new(once()).unwrap();
    sim.remember(MOST);
    sim.run_for(Span::from_ms(13_000));
    let end = sim.built.bench.now();
    let Since::Worked(at) = find(&mut sim, Deed::Lights) else {
        panic!("it was lit");
    };
    assert!((450..550).contains(&ms(at)), "{at:?}");
    sim.go_to(at);
    assert!(sim.is_back() && sim.built.bench.now() == at);
    // There it works, though nothing was left of the seconds before it.
    sim.recall_the_last_seconds();
    assert!(sim.is_back() && sim.built.bench.now() == at);
    let answer = sim.why(wish(Deed::Lights)).unwrap();
    assert!(answer.works(), "{:?}", answer.stop());

    // In no time at all it gets a piece back, and the next goes on from it,
    // with the bench at the end again meanwhile.
    sim.go_to(end);
    sim.recall_the_last_seconds();
    let answer = sim.why(wish(Deed::Lights)).unwrap();
    let mut search = sim.built.search(answer.sought().unwrap());
    let (mut left, mut last) = (200, end);
    let found = loop {
        let since = Since::find(&mut sim.built, &answer, &mut search, Duration::ZERO);
        match since.unwrap() {
            Since::Further(at) => {
                assert!(at < last && left > 0, "{at:?} {left}");
                (last, left) = (at, left - 1);
                sim.go_to(end);
                assert!(!sim.is_back());
            }
            other => break other,
        }
    };
    assert!(left < 199, "it took more than one");
    assert_eq!(found, Since::Worked(at));
}

#[test]
fn what_never_worked_is_not_said_to_have_stopped() {
    let mut sim = Sim::new(once()).unwrap();
    sim.run_for(Span::from_ms(1_000));
    // Recorded only once it was off.
    sim.remember(MOST);
    sim.run_for(Span::from_ms(11_000));
    let since = find(&mut sim, Deed::Lights);
    assert!(
        matches!(since, Since::Never(from) if ms(from) == 1_000),
        "{since:?}"
    );
    assert_eq!(
        since.words("D8"),
        format!(
            "{} D8 {} 1.000 s.",
            tr(
                "It never worked in what is recorded.",
                "Nunca funcionou no que está gravado."
            ),
            tr("did not change since", "não mudou desde")
        )
    );
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn one_click_takes_the_bench_to_when_it_stopped() {
    let sizes: [(Vec2, Theme, &str); 3] = [
        (vec2(1360.0, 860.0), Theme::Light, "1360-day"),
        (vec2(1000.0, 700.0), Theme::Dark, "1000-night"),
        (vec2(390.0, 760.0), Theme::Dark, "390-night"),
    ];
    for (size, theme, name) in sizes {
        let mut harness: Harness<'static, App> = window(size, theme);
        harness.run_steps(4);
        harness.state_mut().sim.open(once()).unwrap();
        harness.state_mut().settle();
        let off = tr("When did it stop?", "Quando parou?");
        let on = |harness: &mut Harness<'static, App>, most| {
            harness.state_mut().sim.remember(most);
            harness.state_mut().sim.restart();
            harness.state_mut().sim.run_for(Span::from_ms(12_000));
            harness.state_mut().sim.running = false;
            harness.state_mut().select(vec![LIGHT]);
            harness.run_steps(40);
        };
        harness.key_press(Key::W);
        on(&mut harness, None);
        // With nothing recorded there is nowhere to look.
        assert!(harness.query_by_label(off).is_none());
        on(&mut harness, MOST);
        let button = harness.get_by_label(off);
        assert!(button.rect().height() >= 32.0);
        picture(&mut harness, &format!("why-since-{name}.png"));
        harness.get_by_label(off).click();
        harness.run_steps(40);
        let sim = &harness.state().sim;
        assert!(sim.is_back() && !sim.running);
        assert!((450..550).contains(&ms(sim.built.bench.now())));
        let said = tr("It worked until here.", "Funcionava até aqui.");
        assert_eq!(harness.query_all_by_label_contains(said).count(), 1);
        // There, it works: it is the instant before it stops.
        assert!(harness.query_by_label(off).is_none());
        picture(&mut harness, &format!("why-since-there-{name}.png"));
    }
}

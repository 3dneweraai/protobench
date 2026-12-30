//! The palette as a person uses it, and what each thing typed finds.

use eframe::egui::{Pos2, Theme};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_project::{LedColor, Project};
use protobench_view::Thing;

use super::*;
use crate::{
    EXAMPLES,
    app::{
        Carry,
        tests::{at, picture, window},
    },
    code::Built,
    panels::SPEEDS,
    sharing::tests::github,
    store::kept,
};

type Window = Harness<'static, App>;

const WIDE: Vec2 = vec2(1360.0, 860.0);
const PHONE: Vec2 = vec2(390.0, 760.0);

/// What a query finds, the nearest first, with nothing used before.
fn found(query: &str) -> Vec<Choice> {
    let wanted = Wanted::of(query);
    let mut found = actions_found(&wanted);
    found.extend(parts_found(query, &wanted));
    ranked(found).into_iter().map(|item| item.choice).collect()
}

/// What it finds first, by what it is remembered by.
fn first(query: &str) -> String {
    found(query).first().map_or_else(String::new, Choice::id)
}

#[test]
fn every_action_has_an_id_of_its_own_and_a_name_in_both_languages() {
    for (n, action) in ACTIONS.iter().enumerate() {
        assert!(!action.id.starts_with(PART), "{}", action.id);
        let again = ACTIONS
            .iter()
            .skip(n + 1)
            .any(|other| other.id == action.id);
        assert!(!again, "{} is there twice", action.id);
        let [english, portuguese] = action.names;
        assert!(!english.is_empty() && !portuguese.is_empty());
        let again = ACTIONS.iter().skip(n + 1);
        let again = again.filter(|other| {
            let [other_english, other_portuguese] = other.names;
            other_english == english || other_portuguese == portuguese
        });
        assert_eq!(again.count(), 0, "{english} is the name of two");
    }
    let speeds = ACTIONS
        .iter()
        .filter(|action| action.id.starts_with("speed"));
    let names: Vec<[&str; 2]> = speeds.map(|action| action.names).collect();
    assert_eq!(names.len(), SPEEDS.len());
    for (names, (_, shown)) in names.iter().zip(SPEEDS) {
        for name in names {
            let says = name.split([' ', ',']).any(|word| word == shown);
            assert!(says, "{name} is not {shown}");
        }
    }
}

#[test]
fn an_action_is_found_in_either_language_with_no_accents_and_by_other_words() {
    for (query, id) in [
        ("run", "run"),
        ("rodar", "run"),
        ("PAUSAR", "pause"),
        ("pause", "pause"),
        ("osciloscópio", "scope"),
        ("osciloscopio", "scope"),
        ("oscilloscope", "scope"),
        ("osclscp", "scope"),
        ("abrir o osciloscópio", "scope"),
        ("monitor serial", "monitor"),
        ("serial monitor", "monitor"),
        ("legendas", "labels"),
        ("labels", "labels"),
        ("desfazer", "undo"),
        ("undo", "undo"),
        ("cadeado", "lock"),
        ("destravar", "lock"),
        ("unlock", "lock"),
        ("mute", "sound"),
        ("debugger", "inside"),
        ("depurador", "inside"),
        ("problems", "problems"),
        ("problemas", "problems"),
        ("2x", "speed 2"),
        ("1/100", "speed 1/100"),
        ("projeto novo", "new"),
        ("new project", "new"),
        ("renomear", "rename"),
        ("girar", "turn"),
        ("flip", "flip"),
        ("virar ao contrario", "flip"),
        ("melhor lado", "best side"),
        ("duplicate", "duplicate"),
        ("duplicar", "duplicate"),
        ("copy", "copy"),
        ("copiar", "copy"),
        ("recortar", "cut"),
        ("paste", "paste"),
        ("colar", "paste"),
        ("move left", "move left"),
        ("mover para a direita", "move right"),
        ("publicar", "github"),
        ("claude", "assistant"),
        ("lista de compras", "shopping"),
        ("shopping list", "shopping"),
        ("comprar", "shopping"),
        ("onde comprar", "shopping"),
        ("schematic", "schematic"),
        ("esquematico", "schematic"),
        ("diagrama", "schematic"),
        ("multimetro", "measures"),
        ("esquematico svg", "schematic svg"),
        ("save as png", "schematic png"),
    ] {
        assert_eq!(first(query), id, "{query}");
    }
    // The pace of the bench does not stand before what measures the heat.
    let heat = found("temp");
    let is_pace = |choice: &Choice| choice.id().starts_with("speed ");
    assert!(heat.iter().filter(|choice| is_pace(choice)).count() < 2);
    // The steps come with the debugger, after it.
    let steps = found("debugger");
    let steps = steps.iter().map(Choice::id);
    assert_eq!(steps.filter(|id| id.starts_with("step")).count(), 4);
    assert!(found("xqzw").is_empty());
}

#[test]
fn a_part_is_found_by_its_name_by_what_it_does_and_by_its_value() {
    type Is = fn(Kind) -> bool;
    let finds = |query: &str, is: Is| {
        let found = found(query);
        let is_it = |choice: &Choice| matches!(choice, Choice::Take(kind) if is(*kind));
        found.iter().position(is_it)
    };
    let whole: [(&str, Is); 13] = [
        ("dht22", |kind| matches!(kind, Kind::Dht22 { .. })),
        ("DHT 22", |kind| matches!(kind, Kind::Dht22 { .. })),
        ("potenciometro", |kind| {
            matches!(kind, Kind::Potentiometer { .. })
        }),
        ("potentiometer", |kind| {
            matches!(kind, Kind::Potentiometer { .. })
        }),
        ("neopixel", |kind| kind == Kind::Ws2812),
        ("10k", |kind| kind == Kind::Resistor { ohms: 10e3 }),
        ("4k7", |kind| kind == Kind::Resistor { ohms: 4_700.0 }),
        ("resistor 10k", |kind| kind == Kind::Resistor { ohms: 10e3 }),
        ("10 kΩ", |kind| kind == Kind::Resistor { ohms: 10e3 }),
        (
            "capacitor 22p",
            |kind| matches!(kind, Kind::Capacitor { farads } if farads < 1e-10),
        ),
        ("led azul", |kind| {
            kind == Kind::Led {
                color: LedColor::Blue,
            }
        }),
        ("blue led", |kind| {
            kind == Kind::Led {
                color: LedColor::Blue,
            }
        }),
        ("led", |kind| {
            kind == Kind::Led {
                color: LedColor::Red,
            }
        }),
    ];
    for (query, is) in whole {
        assert_eq!(finds(query, is), Some(0), "{query}: {:?}", found(query));
    }
    // By what it does, it is among what is found.
    let does: [(&str, Is); 8] = [
        ("temperatura", |kind| {
            matches!(kind, Kind::TemperatureSensor { .. })
        }),
        ("temperature", |kind| matches!(kind, Kind::Dht11 { .. })),
        ("umidade", |kind| matches!(kind, Kind::Dht22 { .. })),
        ("som", |kind| kind == Kind::Buzzer),
        ("sound", |kind| kind == Kind::PassiveBuzzer),
        ("luz", |kind| matches!(kind, Kind::LightSensor { .. })),
        ("light", |kind| matches!(kind, Kind::Led { .. })),
        ("distancia", |kind| {
            matches!(kind, Kind::DistanceSensor { .. })
        }),
    ];
    for (query, is) in does {
        assert!(finds(query, is).is_some(), "{query}: {:?}", found(query));
    }
}

#[test]
fn what_was_used_is_remembered_by_what_it_is_and_not_by_what_it_is_called() {
    let actions = ACTIONS.iter().map(Choice::Act);
    let parts = library::kinds().into_iter().map(Choice::Take);
    let guides = library::kinds().into_iter().map(Choice::Read);
    let examples = places::examples().iter().map(Choice::Open);
    for choice in actions.chain(parts).chain(guides).chain(examples) {
        let id = choice.id();
        let again = Choice::read(&id).map(|choice| choice.id());
        assert_eq!(again.as_deref(), Some(id.as_str()));
        assert_ne!(choice.name(), "");
    }
    let at = Repository::parse("ada/dimmer").unwrap();
    let id = Choice::Visit(at).id();
    assert_eq!(id, "project:ada/dimmer");
    assert_eq!(Choice::read(&id).map(|choice| choice.id()), Some(id));
    // A part of the bench goes with its project.
    assert!(!Choice::See("D1".to_owned()).is_kept());
    // What is no more, or never was.
    for id in [
        "guide:",
        "example:blink.hex",
        "project:not an address",
        "bench:D1",
        "",
        "warp",
        "part:",
        "part:{}",
        r#"part:{"kind":"resistor","ohms":-1}"#,
    ] {
        assert!(Choice::read(id).is_none(), "{id}");
    }
    let kept = serde_json::json!(["run", 7, "scope"]);
    assert_eq!(read_used(&kept), ["run", "scope"]);
    let many = serde_json::json!(vec!["run"; 50]);
    assert_eq!(read_used(&many).len(), USED);
}

#[test]
fn how_a_part_is_wired_is_found_by_asking_so() {
    for query in [
        "how to wire a DHT22",
        "como ligar o dht22",
        "como ligar um DHT22",
        "dht22 wiring",
        "ligação dht22",
    ] {
        let found = ranked(places::guides_found(query));
        let first = found.first().unwrap_or_else(|| panic!("{query}"));
        assert!(
            matches!(first.choice, Choice::Read(Kind::Dht22 { .. })),
            "{query}: {found:?}"
        );
        let how = tr("how to wire it", "como ligar");
        assert!(first.name.ends_with(how), "{}", first.name);
        // The letters of the part are marked, and not those of the question.
        assert_eq!(first.marks.len(), 5, "{query}");
    }
    // One guide is of every color of an LED.
    let leds = places::guides_found("como ligar led");
    let is_led = |item: &Item| matches!(item.choice, Choice::Read(Kind::Led { .. }));
    assert_eq!(leds.iter().filter(|(_, item)| is_led(item)).count(), 1);
    for (query, id) in [
        ("como ligar um LED", "LED"),
        ("como ligar um buzzer", "Buzzer"),
        ("how to wire an LED", "LED"),
    ] {
        let found = ranked(places::guides_found(query));
        assert!(found[0].name.starts_with(id), "{query}: {found:?}");
    }
    // It has to say of what, and to ask.
    for query in ["ligar", "como ligar", "how to wire a", "dht22", "", "how"] {
        assert!(places::guides_found(query).is_empty(), "{query}");
    }
}

#[test]
fn an_example_is_found_by_its_name_in_both_languages_and_by_what_it_shows() {
    let finds = |query: &str| {
        let found = ranked(places::examples_found(&Wanted::of(query)));
        let first = found.into_iter().next();
        first.map(|item| item.choice.id()).unwrap_or_default()
    };
    for query in [
        "crossing",
        "semaforo",
        "Semáforo com pedestre",
        "a button to cross",
    ] {
        assert_eq!(finds(query), "example:Crossing", "{query}");
    }
    assert_eq!(finds("parking"), "example:Parking sensor");
    assert_eq!(finds("sensor de re"), "example:Parking sensor");
    // Each is opened again as itself, and not as another with its program.
    for example in &EXAMPLES {
        let again = Choice::read(&Choice::Open(example).id());
        let again = again.map(|choice| choice.name());
        assert_eq!(again.as_deref(), Some(tr(example.name[0], example.name[1])));
    }
    // All of them, by what they are.
    let all = places::examples_found(&Wanted::of("exemplo"));
    assert_eq!(all.len(), EXAMPLES.len());
}

#[test]
fn the_keys_go_through_the_list_and_never_out_of_it() {
    for (step, from, to) in [
        (Step::Down, 0, 1),
        (Step::Down, 9, 0),
        (Step::Up, 0, 9),
        (Step::Up, 5, 4),
        (Step::PageDown, 0, 4),
        (Step::PageDown, 8, 9),
        (Step::PageUp, 9, 5),
        (Step::PageUp, 2, 0),
        (Step::First, 7, 0),
        (Step::Last, 2, 9),
    ] {
        assert_eq!(step.from(from, 10, 4), to, "{step:?} from {from}");
    }
    // With nothing in it there is nowhere to go.
    for step in [
        Step::Down,
        Step::Up,
        Step::PageDown,
        Step::PageUp,
        Step::Last,
    ] {
        assert_eq!(step.from(0, 0, 0), 0, "{step:?}");
    }
}

#[test]
fn a_shortcut_is_told_as_the_keyboard_has_it() {
    assert_eq!(SHORTCUT.caps(false), ["Ctrl", "K"]);
    assert_eq!(SHORTCUT.caps(true), ["⌘", "K"]);
    let left = actions::action("move left").and_then(|action| action.shortcut);
    assert_eq!(left.map(|left| left.caps(false)), Some(vec!["←"]));
    let redo = actions::action("redo").and_then(|action| action.shortcut);
    assert_eq!(redo.unwrap().caps(false), ["Ctrl", "Shift", "Z"]);
}

/// A window of someone who never opened the palette.
fn fresh(size: Vec2, theme: Theme) -> Window {
    kept::keep_palette(&[]);
    window(size, theme)
}

fn opens(harness: &mut Window) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
    harness.run_steps(3);
    assert!(harness.state().palette.open);
}

/// What a window barely wide has its button in.
fn more() -> &'static str {
    tr(
        "More: what shows and is heard",
        "Mais: o que aparece e se ouve",
    )
}

/// Presses the button that opens it, wherever the window has it.
fn presses_the_button(harness: &mut Window) {
    if !shows(harness, button_name(false)) {
        harness.get_by_label(more()).click();
        harness.run_steps(3);
    }
    harness.get_by_label(button_name(false)).click();
    harness.run_steps(3);
}

fn types(harness: &mut Window, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run_steps(2);
}

fn hits(harness: &mut Window, key: Key) {
    harness.key_press(key);
    harness.run_steps(3);
}

/// Opens it, types this and takes what is first.
fn asks(harness: &mut Window, text: &str) {
    opens(harness);
    types(harness, text);
    hits(harness, Key::Enter);
}

/// Presses the pointer at a place, and lets it go.
fn clicks(harness: &mut Window, place: Pos2) {
    harness.hover_at(place);
    harness.run_steps(1);
    harness.drag_at(place);
    harness.run_steps(1);
    harness.drop_at(place);
    harness.run_steps(3);
}

fn is_open(harness: &Window) -> bool {
    harness.state().palette.open
}

fn shows(harness: &Window, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

/// The ids of what the list has.
fn listed(harness: &Window) -> Vec<String> {
    let items = harness.state().palette.items();
    items.map(|item| item.choice.id()).collect()
}

/// The id of the one the keys are at.
fn chosen(harness: &Window) -> String {
    let palette = &harness.state().palette;
    let item = palette.items().nth(palette.cursor);
    item.map_or_else(String::new, |item| item.choice.id())
}

/// What a line is called for whoever cannot see it.
fn label(id: &str) -> String {
    let action = actions::action(id).unwrap();
    format!("{}, {}", action.called().0, tr("Action", "Ação"))
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_opens_and_closes_by_the_key_by_its_button_and_by_a_click_outside() {
    for size in [WIDE, vec2(1000.0, 700.0), PHONE] {
        let mut harness = fresh(size, Theme::Dark);
        harness.run_steps(4);
        let field = tr("Search everything", "Buscar tudo");
        assert!(!shows(&harness, field));
        opens(&mut harness);
        assert!(harness.get_by_label(field).is_focused());
        harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
        harness.run_steps(3);
        assert!(!is_open(&harness) && !shows(&harness, field));

        presses_the_button(&mut harness);
        assert!(is_open(&harness));
        assert!(harness.get_by_label(field).is_focused());
        hits(&mut harness, Key::Escape);
        assert!(!is_open(&harness));

        opens(&mut harness);
        // On the line of the field nothing closes; under it all, it does.
        let inside = harness.get_by_label(field).rect().center();
        clicks(&mut harness, inside);
        assert!(is_open(&harness));
        clicks(&mut harness, pos2(size.x / 2.0, size.y - 12.0));
        assert!(!is_open(&harness));
        assert_eq!(harness.state().asked, None);

        opens(&mut harness);
        harness.get_by_label(tr("Close", "Fechar")).click();
        harness.run_steps(3);
        assert!(!is_open(&harness));
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn an_action_is_typed_and_done_and_the_next_time_it_is_the_first() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    // In one language and in the other, with accents and without.
    asks(&mut harness, "osciloscopio");
    assert!(!is_open(&harness));
    assert!(harness.state().scope.open);
    asks(&mut harness, "Oscilloscope");
    assert!(!harness.state().scope.open);
    assert_eq!(kept::palette(), ["scope"]);

    // With the pointer.
    opens(&mut harness);
    types(&mut harness, "legendas");
    assert!(harness.state().shown.labels);
    harness.get_by_label(&label("labels")).click();
    harness.run_steps(3);
    assert!(!is_open(&harness));
    assert!(!harness.state().shown.labels);
    assert_eq!(kept::palette(), ["labels", "scope"]);

    // What was used last is what it starts with, and nothing is typed.
    opens(&mut harness);
    assert!(shows(&harness, tr("Used last", "Usados por último")));
    let listed = listed(&harness);
    assert_eq!(listed[..2], ["labels", "scope"]);
    // Every action is there, and once.
    assert_eq!(listed.len(), ACTIONS.len());
    hits(&mut harness, Key::ArrowDown);
    assert_eq!(chosen(&harness), "scope");
    hits(&mut harness, Key::End);
    assert_eq!(chosen(&harness), "portuguese");
    hits(&mut harness, Key::ArrowDown);
    assert_eq!(chosen(&harness), "labels");
    hits(&mut harness, Key::PageDown);
    assert_ne!(chosen(&harness), "labels");
    hits(&mut harness, Key::Home);
    hits(&mut harness, Key::Enter);
    assert!(harness.state().shown.labels);

    // Of two that are as near, the one that was used comes first.
    opens(&mut harness);
    types(&mut harness, "speed");
    assert_eq!(chosen(&harness), "speed 2");
    hits(&mut harness, Key::Escape);
    asks(&mut harness, "4x");
    assert!((harness.state().sim.speed - 4.0).abs() < 1e-9);
    opens(&mut harness);
    types(&mut harness, "speed");
    assert_eq!(chosen(&harness), "speed 4");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_that_is_typed_comes_to_the_hand_and_goes_on_the_bench() {
    let mut harness = fresh(WIDE, Theme::Light);
    harness.run_steps(4);
    // Typed and chosen before the window draws again.
    opens(&mut harness);
    harness.event(Event::Text("resistor 10k".to_owned()));
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    assert!(!is_open(&harness));
    let in_hand = |harness: &Window| match &harness.state().carry {
        Some(Carry::Part { kind, follows, .. }) => Some((*kind, *follows)),
        _ => None,
    };
    let resistor = Kind::Resistor { ohms: 10e3 };
    assert_eq!(in_hand(&harness), Some((resistor, true)));
    let one = at(&harness, "b25", WIDE);
    let hole = one.lerp(at(&harness, "b29", WIDE), 0.5);
    clicks(&mut harness, hole);
    let parts = &harness.state().sim.opened.project.parts;
    assert_eq!(parts.last().map(|part| part.kind), Some(resistor));
    assert_eq!(parts.len(), 4);

    // Opened with something in hand, the hand is empty again.
    asks(&mut harness, "dht22");
    assert!(matches!(
        in_hand(&harness),
        Some((Kind::Dht22 { .. }, true))
    ));
    opens(&mut harness);
    assert_eq!(in_hand(&harness), None);
    // And it was the last thing used.
    assert!(chosen(&harness).starts_with(PART));
    hits(&mut harness, Key::Enter);
    assert!(matches!(
        in_hand(&harness),
        Some((Kind::Dht22 { .. }, true))
    ));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_cannot_be_done_now_says_why_and_is_not_done() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    opens(&mut harness);
    types(&mut harness, "desfazer");
    let why = tr("There is nothing to undo", "Não tem nada pra desfazer");
    let dimmed = format!("{}, {why}", label("undo"));
    assert_eq!(chosen(&harness), "undo");
    assert!(shows(&harness, &dimmed));
    hits(&mut harness, Key::Enter);
    assert!(is_open(&harness));
    let line = harness.get_by_label(&dimmed).rect().center();
    clicks(&mut harness, line);
    assert!(is_open(&harness));
    assert_eq!(kept::palette(), [] as [String; 0]);

    // Once it can be, it is.
    let before = harness.state().sim.opened.project.clone();
    harness.state_mut().change(|project| {
        project.remove_part(0);
    });
    harness.run_steps(2);
    assert!(shows(&harness, &label("undo")));
    hits(&mut harness, Key::Enter);
    assert!(!is_open(&harness));
    assert_eq!(harness.state().sim.opened.project, before);

    // What is done to a part asks for one, and for one that is not locked.
    opens(&mut harness);
    types(&mut harness, "girar");
    let first = actions::action("turn").unwrap();
    assert_eq!(
        (first.stop)(harness.state()),
        Some(tr("Select a part first", "Selecione um componente antes",))
    );
    harness.state_mut().select(vec![1]);
    assert_eq!((first.stop)(harness.state()), None);
    harness.state_mut().lock(&[1], true);
    let locked = crate::select::stays_there();
    assert_eq!((first.stop)(harness.state()), Some(locked));
    let remove = actions::action("remove").unwrap();
    assert!((remove.stop)(harness.state()).is_some());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn no_key_reaches_the_bench_while_it_is_open_and_the_field_from_before_has_them_again() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    // There is something to undo, something selected and code to build.
    harness.state_mut().change(|project| {
        project.remove_part(2);
    });
    harness.state_mut().toggle_files();
    harness.run_steps(4);
    harness.state_mut().select(vec![1]);
    let now = |harness: &Window| {
        let app = harness.state();
        (
            app.sim.opened.project.clone(),
            (app.past.len(), app.future.len()),
            (app.shown, app.listed, app.asked),
            (app.files.open, app.scope.open, app.inside.open),
            app.shows_problems(),
            app.diagram.open,
            (app.sim.running, app.naming.is_some(), app.query.clone()),
        )
    };
    let before = now(&harness);
    opens(&mut harness);
    for key in [
        Key::Space,
        Key::L,
        Key::E,
        Key::O,
        Key::I,
        Key::P,
        Key::F,
        Key::S,
        Key::R,
        Key::V,
        Key::F2,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::Slash,
        Key::Tab,
        Key::Delete,
        Key::Backspace,
        Key::ArrowLeft,
        Key::ArrowDown,
        Key::Home,
    ] {
        hits(&mut harness, key);
        assert!(is_open(&harness), "{key:?}");
        assert_eq!(now(&harness), before, "{key:?}");
    }
    for (modifiers, key) in [
        (Modifiers::COMMAND, Key::Z),
        (Modifiers::COMMAND, Key::Y),
        (Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
        (Modifiers::SHIFT, Key::L),
    ] {
        harness.key_press_modifiers(modifiers, key);
        harness.run_steps(2);
        assert_eq!(now(&harness), before, "{key:?}");
    }
    // Something that cannot be done is first, so that Enter does nothing by
    // itself; and it does not build what is under it either.
    types(&mut harness, "refazer");
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run_steps(2);
    assert_eq!(harness.state().code.built, Built::Not);
    assert_eq!(now(&harness), before);
    // Escape is for it alone: what is selected stays so.
    hits(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    assert_eq!(now(&harness), before);
    // And the keys are of the bench again.
    hits(&mut harness, Key::Space);
    assert!(!harness.state().sim.running);

    // From a field that is being typed in, it opens as well, and gives the
    // keyboard back.
    harness.state_mut().toggle_files();
    harness.run_steps(3);
    harness.state_mut().seek_parts();
    harness.run_steps(3);
    types(&mut harness, "le");
    opens(&mut harness);
    types(&mut harness, "zzz");
    hits(&mut harness, Key::Escape);
    types(&mut harness, "d");
    assert_eq!(harness.state().query, "led");
    assert_eq!(harness.state().palette.query, "zzz");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_key_told_beside_an_action_does_the_same() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    harness.state_mut().select(vec![1]);
    harness.run_steps(2);
    for id in [
        "lock",
        "labels",
        "current",
        "scope",
        "inside",
        "problems",
        "board",
        "shopping",
        "schematic",
        "files",
    ] {
        let action = actions::action(id).unwrap();
        let before = (action.on)(harness.state());
        asks(&mut harness, action.called().0);
        assert_ne!((action.on)(harness.state()), before, "{id} by its name");
        let shortcut = action.shortcut.unwrap();
        harness.key_press_modifiers(shortcut.modifiers, shortcut.key);
        harness.run_steps(3);
        assert_eq!((action.on)(harness.state()), before, "{id} by its key");
    }
    // Turned end for end and back, by its name and by its key.
    let legs = |harness: &Window| harness.state().sim.opened.project.parts[1].legs.clone();
    let before = legs(&harness);
    harness.state_mut().select(vec![1]);
    asks(&mut harness, actions::action("flip").unwrap().called().0);
    assert_ne!(legs(&harness), before);
    hits(&mut harness, Key::V);
    assert_eq!(legs(&harness), before);
    // One hole to a side and back, by its name and by its key.
    asks(
        &mut harness,
        actions::action("move right").unwrap().called().0,
    );
    assert_ne!(legs(&harness), before);
    hits(&mut harness, Key::ArrowLeft);
    assert_eq!(legs(&harness), before);
    // A copy beside it, and one in hand of what was copied.
    let parts = |harness: &Window| harness.state().sim.opened.project.parts.len();
    asks(&mut harness, tr("Duplicate", "Duplicar"));
    assert_eq!(parts(&harness), 4);
    harness.state_mut().undo();
    harness.state_mut().select(vec![1]);
    asks(&mut harness, tr("Copy", "Copiar"));
    asks(&mut harness, tr("Paste", "Colar"));
    let in_hand = matches!(harness.state().carry, Some(Carry::Copies(_)));
    assert!(in_hand && parts(&harness) == 3);
    hits(&mut harness, Key::Escape);
    assert!(harness.state().carry.is_none());
    // The ones that do not stay on.
    asks(&mut harness, tr("Pause", "Pausar"));
    assert!(!harness.state().sim.running);
    hits(&mut harness, Key::Space);
    assert!(harness.state().sim.running);
    harness.state_mut().select(vec![1]);
    asks(&mut harness, actions::action("remove").unwrap().called().0);
    assert_eq!(harness.state().sim.opened.project.parts.len(), 2);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert_eq!(harness.state().sim.opened.project.parts.len(), 3);
    asks(&mut harness, tr("Redo", "Refazer"));
    assert_eq!(harness.state().sim.opened.project.parts.len(), 2);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_opens_a_menu_or_a_field_leaves_it_ready() {
    let mut harness = fresh(WIDE, Theme::Light);
    harness.run_steps(4);
    let has_menu = |harness: &Window| Popup::is_any_open(&harness.ctx);
    asks(&mut harness, tr("Examples", "Exemplos"));
    let [english, portuguese] = EXAMPLES[0].name;
    assert!(shows(&harness, tr(english, portuguese)));
    for id in ["github", "assistant"] {
        // Opened, it puts away the menu that was there.
        opens(&mut harness);
        assert!(!has_menu(&harness));
        types(&mut harness, actions::action(id).unwrap().called().0);
        hits(&mut harness, Key::Enter);
        assert!(!is_open(&harness) && has_menu(&harness), "{id}");
        picture(&mut harness, &format!("palette-opened-{id}.png"));
    }
    hits(&mut harness, Key::Escape);

    // The name of a part is typed right after.
    harness.state_mut().select(vec![1]);
    harness.run_steps(2);
    opens(&mut harness);
    assert_eq!(chosen(&harness), "assistant");
    assert!(listed(&harness).iter().take(8).any(|id| id == "rename"));
    types(&mut harness, tr("rename", "renomear"));
    hits(&mut harness, Key::Enter);
    types(&mut harness, "Lamp");
    hits(&mut harness, Key::Enter);
    let part = &harness.state().sim.opened.project.parts[1];
    assert_eq!(part.name.as_deref(), Some("Lamp"));

    // What is measured shows with the schematic, which it opens.
    asks(&mut harness, "multimetro");
    let diagram = &harness.state().diagram;
    assert!(diagram.open && diagram.measures);

    // And so is what is looked for among the parts, that come in its place.
    asks(&mut harness, "search the parts");
    assert!(harness.state().listed && !harness.state().diagram.open);
    types(&mut harness, "servo");
    assert_eq!(harness.state().query, "servo");

    // The projects are another sheet: one of the two is there at a time.
    asks(&mut harness, tr("Browse projects", "Ver projetos"));
    assert!(harness.state().projects.open && !is_open(&harness));
    opens(&mut harness);
    assert!(!harness.state().projects.open);
    hits(&mut harness, Key::Escape);

    // And so are the versions, by the name and by the key.
    asks(&mut harness, tr("History", "Histórico"));
    assert!(harness.state().history.sheet.open && !is_open(&harness));
    opens(&mut harness);
    assert!(!harness.state().history.sheet.open);
    hits(&mut harness, Key::Escape);
    hits(&mut harness, Key::H);
    assert!(harness.state().history.sheet.open);
}

/// A project of whoever is connected, that is on GitHub: enough of it to be
/// found.
fn publishes(name: &str, repository: &str) {
    let mut project = Project::read(EXAMPLES[4].project).unwrap();
    name.clone_into(&mut project.name);
    let project = project.write().unwrap();
    github()
        .borrow_mut()
        .hold_up("ada", repository, Some(&project));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_part_of_the_bench_is_found_by_its_name_and_by_its_id_and_is_gone_to() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    harness.state_mut().name_part(1, "Abajur da sala");
    for query in ["abajur", "d1", "D1"] {
        harness.state_mut().asked = None;
        harness.state_mut().see_all();
        harness.run_steps(2);
        assert!(harness.state().is_seeing_all());
        opens(&mut harness);
        types(&mut harness, query);
        assert_eq!(chosen(&harness), "bench:D1", "{query}");
        let line = format!("Abajur da sala · D1, {}", tr("On the bench", "Na bancada"));
        assert!(shows(&harness, &line));
        hits(&mut harness, Key::Enter);
        assert_eq!(harness.state().asked, Some(Thing::Part(1)));
        assert!(!harness.state().is_seeing_all());
    }
    // It goes with the project, and is not among what was used.
    assert_eq!(kept::palette(), [] as [String; 0]);

    // On a phone what covers the bench makes way for it.
    let mut harness = fresh(PHONE, Theme::Dark);
    harness.run_steps(4);
    harness.state_mut().listed = true;
    harness.run_steps(2);
    asks(&mut harness, "r1");
    assert_eq!(harness.state().asked, Some(Thing::Part(0)));
    assert!(!harness.state().listed);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_bench_may_change_under_it_and_what_the_keys_are_at_stays_in_sight() {
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    opens(&mut harness);
    types(&mut harness, "led");
    hits(&mut harness, Key::End);
    let last = harness.state().palette.items().last().cloned().unwrap();
    // An assistant puts more of the same on the bench.
    harness.state_mut().change(|project| {
        let light = project.parts[1].clone();
        for n in 20..34 {
            let id = format!("D{n}");
            project.parts.push(Part {
                id,
                ..light.clone()
            });
        }
    });
    harness.run_steps(4);
    let more = listed(&harness);
    assert!(more.contains(&"bench:D33".to_owned()), "{more:?}");
    assert_eq!(chosen(&harness), last.choice.id());
    let line = format!("{}, {}", last.name, last.choice.sort());
    let place = harness.get_by_label(&line).rect();
    assert!(place.top() > 180.0 && place.bottom() < 680.0, "{place:?}");
    // And with another bench, none of the one before is offered.
    harness.state_mut().start_empty();
    harness.run_steps(4);
    let left = listed(&harness);
    assert!(!left.iter().any(|id| id.starts_with("bench:")), "{left:?}");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn an_example_and_a_project_of_ones_own_are_opened_by_name() {
    let mut harness = fresh(WIDE, Theme::Light);
    harness.run_steps(4);
    // With its program, to be opened and not only found.
    let at = crate::projects::tests::publishes("ada", "Luz do corredor", 4, 1);
    let id = format!("{PROJECT}{at}");
    let before = harness.state().sim.opened.project.clone();
    asks(&mut harness, "semaforo com pedestre");
    let [english, portuguese] = EXAMPLES[0].name;
    let name = |harness: &Window| harness.state().sim.opened.project.name.clone();
    assert_eq!(name(&harness), tr(english, portuguese));
    // Undo brings back what was there.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    harness.run_steps(3);
    assert_eq!(harness.state().sim.opened.project, before);

    // It comes from GitHub, asked for when the palette is first opened.
    opens(&mut harness);
    types(&mut harness, "corredor");
    harness.run_steps(40);
    assert_eq!(chosen(&harness), id);
    let line = format!("Luz do corredor, {}", tr("Project", "Projeto"));
    assert!(shows(&harness, &line));
    hits(&mut harness, Key::Enter);
    // Nothing on the bench is lost by it, so nothing is asked.
    assert!(!harness.state().projects.open);
    harness.run_steps(40);
    assert_eq!(name(&harness), "Luz do corredor");
    assert_eq!(kept::palette()[0], id);
    // It is there by its name, with nothing typed.
    opens(&mut harness);
    assert!(shows(&harness, &line));
    hits(&mut harness, Key::Escape);

    // With work that is nowhere else on the bench, it is asked first.
    harness.state_mut().change(|project| project.remove_part(0));
    harness.run_steps(2);
    let bench = harness.state().sim.opened.project.clone();
    asks(&mut harness, "luz do corredor");
    assert!(harness.state().projects.open);
    assert_eq!(harness.state().sim.opened.project.parts, bench.parts);
    picture(&mut harness, "palette-project-asks.png");
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn on_a_phone_the_list_of_problems_makes_way_for_what_is_opened() {
    let [english, portuguese] = EXAMPLES[0].name;
    for (size, stays) in [(PHONE, false), (WIDE, true)] {
        let mut harness = fresh(size, Theme::Light);
        harness.state_mut().listed = false;
        harness.state_mut().toggle_problems();
        harness.run_steps(4);
        assert!(harness.state().shows_problems());
        asks(&mut harness, tr(english, portuguese));
        let app = harness.state();
        assert_eq!(app.sim.opened.project.name, tr(english, portuguese));
        // Beside the bench there is room for it.
        assert_eq!(app.shows_problems(), stays, "{size:?}");
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_guide_of_a_part_opens_where_it_tells_how_to_wire_it() {
    for (size, tag) in [(WIDE, "wide"), (PHONE, "phone")] {
        let mut harness = fresh(size, Theme::Light);
        harness.run_steps(4);
        harness.state_mut().listed = false;
        harness.run_steps(2);
        asks(&mut harness, "how to wire a dht22");
        let told = harness.state().is_told();
        assert!(
            matches!(told, Some((Kind::Dht22 { .. }, crate::card::Page::Wiring))),
            "{told:?}"
        );
        harness.run_steps(6);
        assert!(shows(&harness, tr("Put it on the bench", "Pôr na bancada")));
        picture(&mut harness, &format!("palette-opened-guide-{tag}.png"));
        // It is offered with the part as well, right after it.
        opens(&mut harness);
        types(&mut harness, "dht22");
        let listed = listed(&harness);
        assert!(
            listed[0].starts_with(PART) && listed[1].starts_with(GUIDE),
            "{listed:?}"
        );
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn every_sort_of_thing_is_told_apart_by_day_and_by_night() {
    for (theme, time) in [(Theme::Light, "day"), (Theme::Dark, "night")] {
        for size in [WIDE, vec2(1000.0, 700.0), PHONE] {
            let mut harness = fresh(size, theme);
            harness.run_steps(4);
            publishes("Luz do corredor", "hallway-light");
            publishes(
                "Luz da noite que acende sozinha quando escurece no corredor de casa",
                "night-light-of-the-hallway",
            );
            harness.state_mut().name_part(1, "Luz da sala");
            opens(&mut harness);
            types(&mut harness, "luz");
            harness.run_steps(40);
            let sorts: Vec<&str> = harness
                .state()
                .palette
                .items()
                .map(|item| item.choice.sort())
                .collect();
            for sort in [
                tr("Project", "Projeto"),
                tr("Example", "Exemplo"),
                tr("On the bench", "Na bancada"),
                tr("Part", "Componente"),
            ] {
                assert!(sorts.contains(&sort), "{sort}: {sorts:?}");
            }
            picture(&mut harness, &format!("palette-luz-{time}-{}.png", size.x));
        }
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn the_language_changes_from_it_and_so_does_what_it_says() {
    let system = text::language();
    let mut harness = fresh(WIDE, Theme::Dark);
    harness.run_steps(4);
    asks(&mut harness, "portugues");
    let first = text::language();
    opens(&mut harness);
    let portuguese = shows(&harness, "Falar português, Ação");
    hits(&mut harness, Key::Escape);
    asks(&mut harness, "english");
    let second = text::language();
    opens(&mut harness);
    let english = shows(&harness, "Speak English, Action");
    text::speak(system);
    assert_eq!((first, second), (Language::Portuguese, Language::English));
    assert!(portuguese && english);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_nothing_is_called_says_so_and_offers_what_is_near() {
    let mut harness = fresh(WIDE, Theme::Light);
    harness.run_steps(4);
    opens(&mut harness);
    types(&mut harness, "resistro");
    assert!(shows(
        &harness,
        tr("Perhaps one of these", "Talvez um destes")
    ));
    let nearest = harness.state().palette.items().next().cloned().unwrap();
    let is_resistor = matches!(nearest.choice, Choice::Take(Kind::Resistor { .. }));
    assert!(is_resistor, "{nearest:?}");
    let nearest = format!("{}, {}", nearest.name, nearest.choice.sort());
    assert!(shows(&harness, &nearest));
    picture(&mut harness, "palette-near.png");
    types(&mut harness, "qqqqqqqq");
    assert_eq!(listed(&harness), [] as [String; 0]);
    let says = format!("{} “resistroqqqqqqqq”", tr("Nothing for", "Nada para"));
    assert!(shows(&harness, &says));
    picture(&mut harness, "palette-nothing.png");
    // Enter and the arrows have nothing to do.
    hits(&mut harness, Key::ArrowUp);
    hits(&mut harness, Key::Enter);
    assert!(is_open(&harness));
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn on_a_phone_it_comes_from_above_and_shows_the_bench_what_it_opens() {
    let mut harness = fresh(PHONE, Theme::Dark);
    harness.run_steps(4);
    presses_the_button(&mut harness);
    types(&mut harness, "dht");
    // The lines are over where the keyboard of a phone comes.
    let is_sensor = |item: &&Item| matches!(item.choice, Choice::Take(Kind::Dht22 { .. }));
    let sensor = harness.state().palette.items().find(is_sensor);
    let line = sensor.map(|item| format!("{}, {}", item.name, item.choice.sort()));
    let line = line.unwrap();
    let place = harness.get_by_label(&line).rect();
    assert!(place.bottom() < PHONE.y * 0.6, "{place:?}");
    assert!(place.left() >= 0.0 && place.right() <= PHONE.x, "{place:?}");
    clicks(&mut harness, place.center());
    let app = harness.state();
    let kind = match &app.carry {
        Some(Carry::Part { kind, .. }) => Some(*kind),
        _ => None,
    };
    assert!(matches!(kind, Some(Kind::Dht22 { .. })), "{kind:?}");

    // The files take the window there: they make room for what is asked for.
    harness.state_mut().carry = None;
    harness.state_mut().toggle_files();
    harness.run_steps(3);
    asks(&mut harness, tr("Oscilloscope", "Osciloscópio"));
    let app = harness.state();
    assert!(app.scope.open && !app.files.open);
    // One that was open under them only comes into sight.
    harness.state_mut().toggle_files();
    harness.run_steps(3);
    asks(&mut harness, tr("Oscilloscope", "Osciloscópio"));
    let app = harness.state();
    assert!(app.scope.open && !app.files.open);
    // What a phone has no room for says so.
    let stop = actions::action("assistant").unwrap().stop;
    assert!(stop(harness.state()).is_some());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn it_looks_the_same_by_day_and_by_night_and_nothing_leaves_it() {
    for (theme, time) in [(Theme::Light, "day"), (Theme::Dark, "night")] {
        for size in [WIDE, vec2(1000.0, 700.0), PHONE] {
            let mut harness = fresh(size, theme);
            let servo = Choice::Take(Kind::Servo).id();
            harness.state_mut().palette.used = vec!["scope".to_owned(), servo];
            harness.run_steps(6);
            harness.state_mut().asked = Some(Thing::Part(1));
            for (query, what) in [
                ("", "empty"),
                ("temp", "part"),
                (tr("turn", "girar"), "action"),
                ("led", "led"),
            ] {
                opens(&mut harness);
                if !query.is_empty() {
                    types(&mut harness, query);
                }
                hits(&mut harness, Key::ArrowDown);
                picture(
                    &mut harness,
                    &format!("palette-{what}-{time}-{}.png", size.x),
                );
                let whole = Rect::from_min_size(Pos2::ZERO, size);
                let first = harness.state().palette.items().next().cloned();
                let first = first.map(|item| item.name).unwrap_or_default();
                assert!(!first.is_empty(), "{query}");
                // The inspector under it may have one as well.
                let close = harness.query_all_by_label(tr("Close", "Fechar"));
                assert!(
                    close
                        .map(|node| node.rect())
                        .all(|rect| whole.contains_rect(rect))
                );
                hits(&mut harness, Key::Escape);
            }
            // The button that opens it is the first of the tools, or with
            // what a window barely wide has no room for.
            let name = tr("Undo", "Desfazer");
            let undo = harness.get_by_label(name).rect();
            if let Some(button) = harness.query_by_label(button_name(false)) {
                let tools = harness.state().panels[2];
                assert!(tools.contains_rect(button.rect()));
                assert!(button.rect().right() <= undo.left());
            } else {
                assert!(size.x < 1050.0);
                harness.get_by_label(more()).click();
                harness.run_steps(3);
                picture(&mut harness, &format!("palette-button-{time}.png"));
            }
        }
    }
}

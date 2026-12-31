use eframe::egui::{Event, Key, Modifiers, OutputCommand, Theme, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use protobench_report::{Facts, Outcome, Recorder, fake::Pretend};

use super::*;
use crate::{
    app::tests::{picture, window},
    text::{self, Language},
};

/// Made up: nothing is there, and nothing is ever sent by a test.
const SOMEWHERE: &str = "https://0a1b@reports.example/7";

/// What an engine says when it meets something that is not simulated yet.
const STOPS: &str = "not simulated: the two-wire bus as a slave, at 0x0412";

/// Something that broke on a bench full of what is the person's.
fn caught(message: &str) -> Caught {
    let recorder = Recorder::new(Facts::default());
    let ready = Ready::default();
    ready.hold_project(&Opened::blink().unwrap().project);
    ready.hold_code(Some("void loop() { porch(); }".to_owned()));
    let broke = Broke {
        what: What::Stopped,
        message,
        is_written: true,
        place: None,
        trace: None,
    };
    ready.catch(&recorder, &broke).unwrap()
}

/// Offers of a build that has somewhere to send, or not, with these waiting.
fn offers(address: Option<&str>, messages: &[&str]) -> (Offers, Pretend) {
    let line = Pretend::default();
    let mut offers = Offers::of(Post::new(address, Box::new(line.clone())));
    let all = messages.iter();
    offers
        .waiting
        .extend(all.map(|message| (caught(message), When::Now)));
    (offers, line)
}

pub(crate) fn sent(line: &Pretend) -> Vec<String> {
    let sent = line.sent().into_iter();
    sent.map(|parcel| String::from_utf8(parcel.body).unwrap())
        .collect()
}

#[test]
fn nothing_goes_before_the_person_says_so_and_then_only_what_they_said() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &["one", "two"]);
    // In the middle of something, they are not even asked.
    offers.next(false);
    assert!(!offers.is_asking());
    for _ in 0..3 {
        offers.next(true);
        assert_eq!(offers.arrived(), None);
    }
    assert!(offers.is_asking());
    assert_eq!(sent(&line), [""; 0]);

    // They send it as it is: the project stays.
    let offer = offers.showing.take().unwrap();
    let shown = offer.lines.join("\n");
    offers.send(offer);
    let [first] = sent(&line).try_into().unwrap();
    assert!(first.contains(&shown));
    assert!(!first.contains("porch") && !first.contains("project.json"));
    assert!(offers.arrived().is_some());
    // The next one is asked about too, and goes with the project.
    offers.next(true);
    let mut offer = offers.showing.take().unwrap();
    offer.with_project = true;
    offers.send(offer);
    let second = sent(&line).pop().unwrap();
    assert!(second.contains("porch") && second.contains("project.json"));
    assert!(!store::load_reports());
}

#[test]
fn what_a_real_board_did_goes_only_while_it_is_ticked() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &[]);
    for with_board in [false, true] {
        let mut offer = Offer::new(caught("it broke"), When::Now);
        offer.board = Some("D8 stays low".to_owned());
        offer.with_board = with_board;
        offer.read();
        let shown = offer.lines.join("\n");
        assert_eq!(shown.contains("D8 stays low"), with_board);
        offers.send(offer);
        let went = sent(&line).pop().unwrap();
        assert_eq!(went.contains("D8 stays low"), with_board);
        assert_eq!(went.contains("real-board.txt"), with_board);
        assert!(!went.contains("project.json"));
        assert!(offers.arrived().is_some());
    }
}

#[test]
fn with_nowhere_to_send_it_nothing_goes_whatever_was_said() {
    let (mut offers, line) = offers(None, &["one", "two"]);
    offers.agree(true);
    offers.next(true);
    // It still asks: the report can be copied.
    let offer = offers.showing.take().unwrap();
    offers.send(offer);
    assert_eq!(line.sent(), []);
    let offer = offers.showing.as_ref().unwrap();
    assert_eq!(offer.said, Some(did_not_go()));
}

#[test]
fn once_the_person_says_so_the_next_ones_go_by_themselves_with_no_project() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &["one", "two", "three"]);
    offers.next(true);
    let mut offer = offers.showing.take().unwrap();
    (offer.always, offer.with_project) = (true, true);
    offers.send(offer);
    assert!(store::load_reports());
    for _ in 0..4 {
        // Even with the person in the middle of something: nobody is asked.
        offers.arrived();
        offers.next(false);
        assert!(!offers.is_asking());
    }
    let sent = sent(&line);
    assert_eq!(sent.len(), 3);
    assert!(sent[0].contains("porch"));
    assert!(!sent[1].contains("porch") && !sent[2].contains("porch"));
    // And they can say otherwise at any time.
    offers.agree(false);
    assert!(!store::load_reports());
    offers.waiting.push_back((caught("four"), When::Now));
    offers.next(true);
    assert!(offers.is_asking());
    assert_eq!(line.sent().len(), 3);
}

#[test]
fn one_that_does_not_go_is_said_only_to_who_sent_it() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &["one", "two"]);
    line.answers(Outcome::Offline);
    offers.next(true);
    let offer = offers.showing.take().unwrap();
    offers.send(offer);
    assert_eq!(offers.arrived(), None);
    assert_eq!(offers.showing.take().unwrap().said, Some(did_not_go()));
    // One that goes by itself gives up without a word.
    offers.agree(true);
    offers.next(true);
    assert_eq!(line.sent().len(), 2);
    assert_eq!(offers.arrived(), None);
    offers.next(true);
    assert!(!offers.is_asking());
    assert_eq!(line.sent().len(), 2);
}

#[test]
fn a_page_is_given_what_it_shows_and_what_it_would_send_and_no_more() {
    let caught = caught("it broke");
    let bare = page(&caught, None, true);
    assert!(bare["post"].is_null());
    assert_eq!(bare["always"], false);
    let address = Address::read(SOMEWHERE).unwrap();
    let given = page(&caught, Some(&address), false);
    assert_eq!(given["always"], false);
    let post = &given["post"];
    let url = post["url"].as_str().unwrap();
    assert!(url.starts_with("https://reports.example/api/7/envelope/"));
    let [alone, whole] = ["alone", "whole"].map(|which| {
        let shown = given[which].as_str().unwrap();
        let posted = post[which].as_str().unwrap();
        assert!(posted.contains(&caught.report.text()));
        [shown, posted].map(|text| text.contains("porch"))
    });
    assert_eq!((alone, whole), ([false, false], [true, true]));
    // Every word the page asks for is there.
    let words = given["words"].as_object().unwrap();
    let asked = include_str!("../../../../web/index.html").split("words.");
    for asked in asked.skip(1) {
        let end = asked.find(|c: char| !c.is_ascii_lowercase() && c != '_');
        let word = &asked[..end.unwrap()];
        assert!(words[word].is_string(), "{word}");
    }
}

type Window = Harness<'static, App>;

fn shows(harness: &Window, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

fn click(harness: &mut Window, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(3);
}

/// A window of a build that has somewhere to send.
pub(crate) fn sends(harness: &mut Window) -> Pretend {
    let line = Pretend::default();
    harness.state_mut().offers.post = Post::new(Some(SOMEWHERE), Box::new(line.clone()));
    line
}

fn stops(harness: &mut Window, error: &str) {
    harness.state_mut().sim.error = Some(error.to_owned());
    harness.run_steps(4);
}

/// Every button and every tick is whole inside of the window.
fn fits(harness: &Window, labels: &[&str]) {
    let screen = harness.ctx.content_rect();
    for label in labels {
        let rect = harness.get_by_label(label).rect();
        assert!(screen.contains_rect(rect), "{label}: {rect:?}");
    }
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_simulation_that_stops_by_our_fault_is_asked_about_once() {
    let system = text::language();
    for (size, theme, language) in [
        (vec2(1360.0, 860.0), Theme::Dark, Language::English),
        (vec2(1360.0, 860.0), Theme::Light, Language::Portuguese),
        (vec2(390.0, 760.0), Theme::Dark, Language::Portuguese),
        (vec2(390.0, 760.0), Theme::Light, Language::English),
        (vec2(520.0, 420.0), Theme::Dark, Language::Portuguese),
    ] {
        text::speak(language);
        let name = format!("report-{}-{}", size.x, language.code());
        let mut harness = window(size, theme);
        let line = sends(&mut harness);
        harness.run_steps(4);
        assert!(!harness.state().offers.is_asking());
        stops(&mut harness, STOPS);
        let title = title(What::Simulation, When::Now);
        assert!(shows(&harness, title));
        let (project, _) = with_project();
        let (always, _) = without_asking();
        let (send, not_now) = (tr("Send", "Enviar"), tr("Not now", "Agora não"));
        fits(&harness, &[send, not_now, tr("Copy", "Copiar")]);
        picture(&mut harness, &format!("{name}.png"));

        // What would go shows whole, and the project in it only when ticked.
        let see = tr("See exactly what goes", "Ver exatamente o que vai");
        harness.get_by_label(see).scroll_to_me();
        harness.run_steps(3);
        click(&mut harness, see);
        harness.get_by_label(project).scroll_to_me();
        harness.run_steps(3);
        let lines = |harness: &Window| {
            let offer = harness.state().offers.showing.as_ref();
            offer.unwrap().lines.join("\n")
        };
        assert!(!lines(&harness).contains("project.json"));
        click(&mut harness, project);
        assert!(lines(&harness).contains("project.json"));
        fits(&harness, &[send, not_now, project]);
        picture(&mut harness, &format!("{name}-open.png"));
        assert_eq!(line.sent(), []);
        assert!(shows(&harness, always));

        click(&mut harness, send);
        assert!(!shows(&harness, title));
        let sent = sent(&line);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].contains("not simulated") && sent[0].contains("project.json"));
        let said = harness.state().said.clone().unwrap().0;
        assert_eq!(
            said,
            tr(
                "The report was sent. Thank you.",
                "O relato foi enviado. Obrigado."
            )
        );

        // Started over, it stops the same way: nobody is asked again.
        harness.state_mut().sim.error = None;
        harness.run_steps(2);
        stops(&mut harness, STOPS);
        assert!(!shows(&harness, title));
        assert_eq!(line.sent().len(), 1);
    }
    text::speak(system);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn with_nowhere_to_send_it_a_report_is_copied_or_told_in_an_issue() {
    for (size, theme) in [
        (vec2(1360.0, 860.0), Theme::Light),
        (vec2(390.0, 760.0), Theme::Dark),
    ] {
        let mut harness = window(size, theme);
        harness.run_steps(3);
        let stopped = caught("it broke");
        let report = stopped.report.clone();
        let waiting = &mut harness.state_mut().offers.waiting;
        waiting.push_back((stopped, When::LastTime));
        harness.run_steps(4);
        assert!(shows(&harness, title(What::Stopped, When::LastTime)));
        assert!(shows(&harness, ways(false)));
        assert!(!shows(&harness, tr("Send", "Enviar")));
        assert!(!shows(&harness, without_asking().0));
        picture(&mut harness, &format!("report-nowhere-{}.png", size.x));

        let commands = |harness: &Window| harness.output().platform_output.commands.clone();
        harness.get_by_label(tr("Copy", "Copiar")).click();
        harness.step();
        let copied = |command: &OutputCommand| matches!(command, OutputCommand::CopyText(text) if *text == report.text());
        let mut found = commands(&harness).iter().any(copied);
        harness.step();
        found |= commands(&harness).iter().any(copied);
        assert!(found, "the report was not copied");
        assert!(shows(&harness, tr("Copied.", "Copiado.")));

        harness
            .get_by_label(tr("Open an issue", "Abrir uma issue"))
            .click();
        let opened = |command: &OutputCommand| matches!(command, OutputCommand::OpenUrl(open) if open.url == report.issue());
        harness.step();
        let mut found = commands(&harness).iter().any(opened);
        harness.step();
        found |= commands(&harness).iter().any(opened);
        assert!(found, "no issue was opened");
        // It is still there, until it is put away: by Escape as well.
        assert!(harness.state().offers.is_asking());
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().offers.is_asking());
    }
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn nobody_is_interrupted_and_the_keys_are_not_of_the_bench_while_asking() {
    let mut harness = window(vec2(1360.0, 860.0), Theme::Dark);
    let line = sends(&mut harness);
    harness.run_steps(3);
    // A name is being typed: it is asked about after.
    harness.state_mut().asked = Some(protobench_view::Thing::Part(1));
    harness.key_press(Key::F2);
    harness.run_steps(3);
    harness.event(Event::Text("Porch".to_owned()));
    stops(&mut harness, STOPS);
    assert!(!harness.state().offers.is_asking());
    harness.key_press(Key::Enter);
    harness.run_steps(4);
    assert!(harness.state().offers.is_asking());
    // The one that is safe has the focus. With none on it, a key that does
    // something on the bench does nothing there.
    harness.key_press(Key::Tab);
    harness.run_steps(2);
    let was = harness.state().scope.open;
    harness.key_press(Key::O);
    harness.run_steps(2);
    assert_eq!(harness.state().scope.open, was);
    click(&mut harness, tr("Not now", "Agora não"));
    assert!(!harness.state().offers.is_asking());
    assert_eq!(line.sent(), []);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn whether_they_go_without_asking_is_changed_where_the_language_is() {
    let name = tr("Send crash reports", "Enviar relatos de falha");
    for size in [vec2(1360.0, 860.0), vec2(390.0, 760.0)] {
        let mut harness = window(size, Theme::Light);
        harness.run_steps(3);
        // A build that sends nothing has nothing to say of it.
        click(&mut harness, tr("Language", "Idioma"));
        assert!(!shows(&harness, name));
        sends(&mut harness);
        harness.run_steps(3);
        fits(&harness, &[name]);
        picture(&mut harness, &format!("report-choice-{}.png", size.x));
        assert!(!harness.state().offers.always);
        click(&mut harness, name);
        assert!(harness.state().offers.always && store::load_reports());
        if !shows(&harness, name) {
            click(&mut harness, tr("Language", "Idioma"));
        }
        click(&mut harness, name);
        assert!(!harness.state().offers.always && !store::load_reports());
    }
}

/// Opens the place to tell of a problem from the menu it is in.
fn asks_to_tell(harness: &mut Window) {
    click(harness, tr("Language", "Idioma"));
    click(harness, tell());
    // The picture of the bench comes a frame or two later.
    harness.run_steps(6);
    assert!(harness.state().offers.is_asking());
}

fn writes(harness: &mut Window, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run_steps(3);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_problem_is_told_of_from_the_palette_and_by_a_key_that_is_not_its_own() {
    let mut harness = window(vec2(1360.0, 860.0), Theme::Dark);
    harness.run_steps(3);
    let opens = |harness: &mut Window| {
        harness.key_press_modifiers(Modifiers::COMMAND, Key::K);
        harness.run_steps(3);
    };
    opens(&mut harness);
    // The palette has the keys while it is there.
    harness.key_press(Key::F1);
    harness.run_steps(3);
    assert!(!harness.state().offers.is_asking());
    writes(&mut harness, tell());
    harness.key_press(Key::Enter);
    harness.run_steps(6);
    assert!(harness.state().offers.is_asking());
    // What is written goes in the report, and the palette does not come over
    // it.
    opens(&mut harness);
    writes(&mut harness, "It is dark");
    let offer = harness.state().offers.showing.as_ref().unwrap();
    assert_eq!(offer.saw, "It is dark");
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().offers.is_asking());

    harness.key_press(Key::F1);
    harness.run_steps(6);
    assert!(harness.state().offers.is_asking());
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn a_person_tells_of_a_problem_in_their_words_and_with_what_they_tick() {
    let system = text::language();
    for (size, theme, language) in [
        (vec2(1360.0, 860.0), Theme::Dark, Language::Portuguese),
        (vec2(1360.0, 860.0), Theme::Light, Language::English),
        (vec2(390.0, 760.0), Theme::Light, Language::Portuguese),
        (vec2(390.0, 760.0), Theme::Dark, Language::English),
        (vec2(520.0, 420.0), Theme::Light, Language::English),
    ] {
        text::speak(language);
        let name = format!("report-tell-{}-{}", size.x, language.code());
        let mut harness = window(size, theme);
        let line = sends(&mut harness);
        let project = &mut harness.state_mut().sim.opened.project;
        project.repository = Some("ada/hideout".to_owned());
        harness.run_steps(4);
        asks_to_tell(&mut harness);
        let (send, not_now) = (tr("Send", "Enviar"), tr("Not now", "Agora não"));
        fits(&harness, &[send, not_now, what_you_saw()]);
        picture(&mut harness, &format!("{name}.png"));

        // With nothing written there is nothing to send.
        click(&mut harness, send);
        assert!(harness.state().offers.is_asking());
        assert_eq!(line.sent(), []);

        harness.get_by_label(what_you_saw()).click();
        harness.run_steps(2);
        writes(&mut harness, "The LED o/ is dark");
        // A slash is a letter here, and goes to no search.
        let offer = harness.state().offers.showing.as_ref().unwrap();
        assert_eq!(offer.saw, "The LED o/ is dark");
        assert!(offer.lines.join("\n").contains("The LED o/ is dark"));

        let (photo, _) = with_picture();
        harness.get_by_label(photo).scroll_to_me();
        harness.run_steps(3);
        click(&mut harness, photo);
        fits(&harness, &[send, not_now, photo]);
        picture(&mut harness, &format!("{name}-photo.png"));
        let (run, _) = with_run();
        harness.get_by_label(run).scroll_to_me();
        harness.run_steps(3);
        // Not until it is ticked.
        let goes = |harness: &Harness<'static, App>| {
            let offer = harness.state().offers.showing.as_ref().unwrap();
            offer.lines.join("\n").contains("run.json")
        };
        assert!(!goes(&harness));
        click(&mut harness, run);
        assert!(goes(&harness));
        fits(&harness, &[send, not_now, run]);
        picture(&mut harness, &format!("{name}-run.png"));
        // The next ones are asked about whatever is said here.
        assert!(!shows(&harness, without_asking().0));

        click(&mut harness, send);
        assert!(!harness.state().offers.is_asking());
        let [parcel] = line.sent().try_into().unwrap();
        let sent = String::from_utf8_lossy(&parcel.body);
        assert!(sent.contains("The LED o/ is dark") && sent.contains("screenshot.png"));
        assert!(!sent.contains("project.json"));
        // Whoever gets it opens it, and it is the same run.
        let run = sent.lines().find(|line| line.contains("\"run\":")).unwrap();
        let bundle = crate::Bundle::read(run).unwrap();
        assert_eq!(bundle.opened.project.repository, None);
        assert!(!sent.contains("hideout"));
        assert!(bundle.run.unwrap().unwrap().sum().is_some());
        let png = parcel.body.windows(4).position(|four| four == b"\x89PNG");
        let shown = preview::decode(&parcel.body[png.unwrap()..]).unwrap();
        assert_eq!(shown.resolution(), [960, 600]);
        // It is a picture of something, and not one color.
        let first = shown.pixels().first();
        assert!(shown.pixels().iter().any(|pixel| Some(pixel) != first));
        assert_eq!(harness.state().offers.draft, "");
    }
    text::speak(system);
}

#[test]
#[ignore = "needs a GPU, or lavapipe"]
fn what_was_written_and_not_sent_is_there_the_next_time() {
    let mut harness = window(vec2(1360.0, 860.0), Theme::Dark);
    harness.run_steps(3);
    // The keyboard alone is enough, and the field is ready to be written in.
    harness.key_press(Key::F1);
    harness.run_steps(4);
    assert!(harness.state().offers.is_asking());
    writes(&mut harness, "It is dark");
    // With nowhere to send it, no picture is taken: it could not go.
    assert!(!shows(&harness, with_picture().0));
    assert!(!shows(&harness, tr("Send", "Enviar")));
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().offers.is_asking());
    harness.key_press(Key::F1);
    harness.run_steps(4);
    let offer = harness.state().offers.showing.as_ref().unwrap();
    assert_eq!(offer.saw, "It is dark");
    assert!(offer.lines.join("\n").contains("It is dark"));
    // As often as they like: it is not a fault that was told of already.
    let first = offer.caught.report.id.clone();
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    harness.key_press(Key::F1);
    harness.run_steps(4);
    let offer = harness.state().offers.showing.as_ref().unwrap();
    assert_ne!(offer.caught.report.id, first);
}

#[test]
fn what_another_window_was_told_holds_in_this_one() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &["one"]);
    offers.agree(true);
    // Said somewhere else, and this one has not heard of it.
    store::save_reports(false);
    offers.next(true);
    assert!(offers.is_asking());
    assert_eq!(line.sent(), []);
}

#[test]
fn one_that_does_not_go_takes_nothing_from_the_one_being_written() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &[]);
    let recorder = Recorder::new(Facts::default());
    let tells = |offers: &mut Offers, saw: &str| {
        let mut offer = Offer::new(offers.ready.told(&recorder), When::Now);
        saw.clone_into(&mut offer.saw);
        offers.showing = Some(offer);
    };
    tells(&mut offers, "the first");
    line.answers(Outcome::Offline);
    let first = offers.showing.take().unwrap();
    offers.send(first);
    tells(&mut offers, "the second");
    assert_eq!(offers.arrived(), None);
    let second = offers.showing.take().unwrap();
    assert_eq!(second.saw, "the second");
    // The one that did not go is there once this is put away.
    offers.put_away(second);
    offers.next(true);
    let first = offers.showing.take().unwrap();
    assert_eq!(
        (first.saw.as_str(), first.said),
        ("the first", Some(did_not_go()))
    );
    // And one that goes erases nothing that was written since.
    line.answers(Outcome::Answered(200));
    offers.send(first);
    assert!(offers.arrived().is_some());
    assert_eq!(offers.draft, "the second");
}

#[test]
fn what_nothing_was_said_of_is_left_for_the_next_window() {
    let (mut offers, _) = offers(Some(SOMEWHERE), &["one"]);
    assert_eq!(offers.unanswered().unwrap().report.fault.message, "one");
    assert!(offers.unanswered().is_none());
    // Not what the person tells, nor what they answered.
    let recorder = Recorder::new(Facts::default());
    let told = Offer::new(offers.ready.told(&recorder), When::Now);
    offers.showing = Some(told);
    assert!(offers.unanswered().is_none());
    offers.waiting.push_back((caught("two"), When::Now));
    offers.next(true);
    let offer = offers.showing.take().unwrap();
    offers.put_away(offer);
    assert!(offers.unanswered().is_none());
}

#[test]
fn what_a_person_tells_never_goes_by_itself() {
    let (mut offers, line) = offers(Some(SOMEWHERE), &[]);
    offers.agree(true);
    let recorder = Recorder::new(Facts::default());
    let mut offer = Offer::new(offers.ready.told(&recorder), When::Now);
    assert!(offer.is_empty());
    "it is dark".clone_into(&mut offer.saw);
    offer.tell(&recorder);
    assert!(!offer.is_empty());
    offers.showing = Some(offer);
    for _ in 0..3 {
        offers.next(true);
    }
    assert_eq!(line.sent(), []);
    // One that does not go is still there, with all that was written.
    line.answers(Outcome::Offline);
    let offer = offers.showing.take().unwrap();
    offers.send(offer);
    assert_eq!(offers.arrived(), None);
    let offer = offers.showing.take().unwrap();
    assert_eq!(offer.saw, "it is dark");
    offers.put_away(offer);
    assert_eq!(offers.draft, "it is dark");
}

//! About what the list costs, as the panel tells it. The prices are in a
//! table on the page where the parts are bought, and are asked for only when
//! the list is opened or a project is to be published: of our own page, with nothing said of the project or
//! of who asks. With no table there is no estimate, and nothing is said of
//! it: the list is as it was. A desktop keeps the last table it read.

use std::{fmt, rc::Rc};

use eframe::egui::{self, Align, Layout, RichText, Ui};
use protobench_project::{Buy, Cost, Estimate, Prices, Region};
use protobench_publish::{Method, Request};

use super::{Tables, laid};
use crate::{
    net::Net,
    store,
    text::{Language, language, of, tr},
    theme,
};

/// How tall what is said under the list is.
pub(super) const FOOT: f32 = 62.0;
/// For how long a table that came is good, and after how long one that did
/// not come is asked for again, in seconds.
const GOOD: f64 = 3600.0;
const AGAIN: f64 = 30.0;

/// The table of prices, and where the person buys.
#[derive(Default)]
pub(crate) struct Costs {
    prices: Option<Rc<Prices>>,
    /// What was picked. Until then it goes by the language.
    region: Option<Region>,
    line: Option<Box<dyn Net>>,
    /// Whether what was kept was looked at.
    is_ready: bool,
    is_wanted: bool,
    /// Before this it is not asked for again.
    next: f64,
}

impl fmt::Debug for Costs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Costs")
            .field("prices", &self.prices)
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

/// Asks for the table: of our page, and with nothing that tells who asks.
fn ask() -> Request {
    // A page in a browser has it beside itself.
    let url = if cfg!(target_arch = "wasm32") {
        "shop/prices.json".to_owned()
    } else {
        format!("{}prices.json", protobench_publish::SHOP)
    };
    Request {
        method: Method::Get,
        url,
        token: None,
        accept: "application/json",
        body: None,
    }
}

#[cfg(not(test))]
fn line(ctx: &egui::Context) -> Box<dyn Net> {
    Box::new(crate::net::Line::new(ctx))
}

#[cfg(not(test))]
pub(crate) fn today() -> protobench_project::Day {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
    protobench_project::Day::at(now.map_or(0, |since| since.as_secs()))
}

/// The table read last, from the file it is kept in.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn load() -> Option<String> {
    let folder = protobench_publish::native::folder()?;
    std::fs::read_to_string(folder.join("prices.json")).ok()
}

/// Keeps it for when there is no network. One that is not kept is asked for
/// next time, as any other.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
fn save(table: &str) {
    let Some(folder) = protobench_publish::native::folder() else {
        return;
    };
    let kept = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(folder.join("prices.json"), table));
    if let Err(error) = kept {
        eprintln!("protobench: the prices were not kept: {error}");
    }
}

/// A page is there only when what is beside it is.
#[cfg(target_arch = "wasm32")]
fn load() -> Option<String> {
    None
}

#[cfg(target_arch = "wasm32")]
fn save(_: &str) {}

#[cfg(test)]
pub(crate) use pretend::today;
#[cfg(test)]
use pretend::{line, load, save};

/// With a capital, to begin a line.
fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// What there is to say of the cost of a list.
pub(super) struct Told {
    region: Region,
    lines: Vec<Option<Cost>>,
    sum: Option<Estimate>,
}

impl Costs {
    /// There is something to tell the cost of: the prices are wanted.
    pub(crate) fn want(&mut self) {
        self.is_wanted = true;
    }

    /// Asks for the table when it is wanted, and takes the one that came.
    pub(crate) fn keep_up(&mut self, ctx: &egui::Context, now: f64) {
        let is_wanted = std::mem::take(&mut self.is_wanted);
        if is_wanted && !self.is_ready {
            self.is_ready = true;
            self.region = store::load_region();
            self.prices = load().and_then(|table| Prices::read(&table)).map(Rc::new);
        }
        if is_wanted && now >= self.next {
            self.next = now + AGAIN;
            let line = self.line.get_or_insert_with(|| line(ctx));
            line.send(ask());
        }
        let answer = self.line.as_mut().and_then(|line| line.take());
        if let Some(Ok(answer)) = answer
            && answer.status == 200
            && let Some(prices) = Prices::read(&answer.body)
        {
            self.prices = Some(Rc::new(prices));
            self.next = now + GOOD;
            save(&answer.body);
        }
    }

    /// The table that was read last.
    pub(crate) fn prices(&self) -> Option<Rc<Prices>> {
        self.prices.clone()
    }

    fn region(&self) -> Region {
        self.region.unwrap_or(match language() {
            Language::English => Region::World,
            Language::Portuguese => Region::Brazil,
        })
    }

    /// What each line of this list costs, and the sum of `left`, the ones that
    /// are still to be bought, when anything in it has a price somewhere.
    pub(super) fn of(&self, list: &[Buy], left: &[Buy]) -> Option<Told> {
        let (prices, today, region) = (self.prices.as_ref()?, today(), self.region());
        let sums = Region::ALL.map(|region| prices.estimate(left, region, today));
        if sums.iter().all(Option::is_none) {
            return None;
        }
        let lines = list.iter().map(|buy| prices.cost(buy, region, today));
        Some(Told {
            region,
            lines: lines.collect(),
            sum: sums.into_iter().nth(region as usize).flatten(),
        })
    }

    /// Under the list: the sum, and in what money.
    pub(super) fn foot(&mut self, ui: &mut Ui, told: &Told) {
        let t = theme::of(ui);
        ui.add_space(9.0);
        let sum = match &told.sum {
            Some(sum) => capital(&of(sum.total.words(told.region))),
            None => tr("No price known here yet", "Ainda sem preço por aqui").to_owned(),
        };
        ui.label(RichText::new(sum).font(theme::medium(14.0)).color(t.ink));
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            let about = tr("Estimate, without delivery", "Estimativa, sem o frete");
            ui.label(RichText::new(about).size(11.5).color(t.ink_dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let moneys = Region::ALL.map(|region| (region, region.money()));
                if let Some(region) = theme::segmented(ui, &moneys, told.region) {
                    self.region = Some(region);
                    store::save_region(region);
                }
            });
        });
    }
}

impl Told {
    /// What the line of that number costs, for under its name.
    pub(super) fn line(&self, n: usize) -> Option<String> {
        let cost = self.lines.get(n)?.as_ref()?;
        let price = capital(&of(cost.price.words(self.region)));
        Some(match cost.packs_words() {
            Some(packs) => format!("{price} · {}", of(packs)),
            None => price,
        })
    }

    /// The rest there is to say of the sum: how old the prices are, what is
    /// not in it, and the kit that makes it cheaper, each with its title. The
    /// list is of what is still to be bought.
    fn notes(&self, list: &[Buy]) -> Vec<(Option<String>, String)> {
        let Some(sum) = &self.sum else {
            return Vec::new();
        };
        let mut notes = Vec::new();
        if let Some(kit) = &sum.kit {
            let name = of(kit.name.clone());
            let title = format!(
                "{}: {name}",
                tr("Cheaper with a kit", "Mais barato com um kit")
            );
            let (inside, all) = (kit.inside, list.len());
            let has = if inside == all {
                match language() {
                    Language::English => format!("It has all {all} of these things."),
                    Language::Portuguese => format!("Já vem com as {all} coisas da lista."),
                }
            } else {
                match language() {
                    Language::English => format!("It has {inside} of these {all} things."),
                    Language::Portuguese => {
                        format!("Já vem com {inside} das {all} coisas da lista.")
                    }
                }
            };
            let price = capital(&of(kit.price.words(self.region)));
            let mut text = format!("{price}. {has}");
            if kit.total != kit.price {
                let rest = tr("With the rest", "Com o resto");
                let total = of(kit.total.words(self.region));
                text = format!("{text} {rest}: {total}.");
            }
            notes.push((Some(title), text));
        }
        let mut text = format!("{}.", of(sum.seen_words()));
        if !sum.unknown.is_empty() {
            let names = sum.unknown.iter().filter_map(|n| list.get(*n));
            let names: Vec<String> = names.map(|buy| of(buy.good.name())).collect();
            let missing = tr(
                "Not counted, for lack of a price",
                "Fora da conta, por falta de preço",
            );
            text = format!("{text} {missing}: {}.", names.join(", "));
        }
        notes.push((None, text));
        notes
    }
}

impl Tables<'_> {
    /// After the last line of the list, what else there is to know of the sum.
    pub(super) fn notes(&mut self, ui: &mut Ui, list: &[Buy]) {
        let t = theme::of(ui);
        let notes = self.told.as_ref().map(|told| told.notes(list));
        for (title, text) in notes.unwrap_or_default() {
            ui.add_space(10.0);
            let wide = ui.available_width();
            let title = title.map(|title| (title, theme::medium(12.5), t.ink));
            let text = (text, theme::regular(11.5), t.ink_dim);
            for (text, font, ink) in title.into_iter().chain([text]) {
                let laid = laid(ui, &text, font, ink, (wide, 12));
                let size = egui::vec2(wide, laid.size().y + 2.0);
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                let label = || egui::WidgetInfo::labeled(egui::Role::Label, true, &text);
                response.widget_info(label);
                self.text(ui, rect.min, laid, ink);
            }
        }
        ui.add_space(8.0);
    }
}

/// A page in memory, for tests: nothing leaves the machine, and nothing of
/// the person's is read.
#[cfg(test)]
pub(super) mod pretend {
    use std::cell::RefCell;

    use eframe::egui;
    use protobench_project::Day;
    use protobench_publish::{Request, Response};

    use crate::net::Net;

    thread_local! {
        /// The table on the page, when the page can be reached.
        static TABLE: RefCell<Option<(u16, String)>> = const { RefCell::new(None) };
        static KEPT: RefCell<Option<String>> = const { RefCell::new(None) };
        static ASKED: RefCell<Vec<Request>> = const { RefCell::new(Vec::new()) };
    }

    /// Puts a table on the page, or takes the page away.
    pub(crate) fn serve(table: Option<(u16, &str)>) {
        let table = table.map(|(status, body)| (status, body.to_owned()));
        TABLE.with(|there| *there.borrow_mut() = table);
    }

    /// The requests since it was asked last.
    pub(super) fn asked() -> Vec<Request> {
        ASKED.with(|asked| std::mem::take(&mut *asked.borrow_mut()))
    }

    pub(super) fn forget() {
        KEPT.with(|kept| *kept.borrow_mut() = None);
    }

    pub(super) fn load() -> Option<String> {
        KEPT.with(|kept| kept.borrow().clone())
    }

    pub(super) fn save(table: &str) {
        KEPT.with(|kept| *kept.borrow_mut() = Some(table.to_owned()));
    }

    /// It is always the same day, and the pictures are always the same.
    pub(crate) fn today() -> Day {
        Day::read("2026-12-30").unwrap()
    }

    struct There {
        is_asked: bool,
    }

    impl Net for There {
        fn send(&mut self, request: Request) {
            self.is_asked = true;
            ASKED.with(|asked| asked.borrow_mut().push(request));
        }

        fn take(&mut self) -> Option<Result<Response, String>> {
            std::mem::take(&mut self.is_asked).then(|| {
                let table = TABLE.with(|table| table.borrow().clone());
                let (status, body) = table.ok_or("no network")?;
                Ok(Response {
                    status,
                    body,
                    again: None,
                })
            })
        }
    }

    pub(super) fn line(_: &egui::Context) -> Box<dyn Net> {
        Box::new(There { is_asked: false })
    }

    /// Prices made up for the parts of the examples, but for the light sensor.
    pub(crate) const PRICES: &str = r#"{
        "months": 6, "seen": "2026-12-30",
        "prices": {
            "uno": { "br": [60, 110], "world": [12, 28] },
            "breadboard": { "br": [12, 25], "world": [3, 6] },
            "resistor": { "pack": 100, "br": [8, 15], "world": [2, 5] },
            "led": { "pack": 10, "br": [4, 8], "world": [1, 3], "seen": "2026-11-02" },
            "button": { "pack": 10, "br": [3, 6] },
            "buzzer": { "br": [3, 7] },
            "keypad": { "br": [9, 18] },
            "dht11": { "br": [10, 20] },
            "jumper": { "pack": 40, "br": [10, 20], "world": [3, 7] }
        },
        "kits": { "starter": {
            "name": ["Starter kit", "Kit iniciante"], "br": [90, 120],
            "has": { "uno": 1, "breadboard": 1, "resistor:220 Ω": 10, "resistor:10 kΩ": 10,
                "led:red": 5, "led:yellow": 5, "led:green": 5, "led:blue": 5, "button": 5,
                "jumper:male-male": 65 }
        } }
    }"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prices_are_asked_of_our_page_and_nothing_is_told_there() {
        let request = ask();
        assert_eq!(
            request.url,
            format!("{}prices.json", protobench_publish::SHOP)
        );
        assert_eq!((request.token, request.body), (None, None));
        assert_eq!(request.method, Method::Get);
    }

    #[test]
    fn a_line_begins_with_a_capital() {
        for (text, wanted) in [("about", "About"), ("até", "Até"), ("", "")] {
            assert_eq!(capital(text), wanted);
        }
    }
}

// A test runner on a pull request may have no GPU, so these wait to be asked
// for, like the others that open a window.
#[cfg(test)]
mod window_tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::{pretend::PRICES, *};
    use crate::{
        app::{
            App,
            tests::{picture, window},
        },
        sharing::tests::shows,
    };

    type Window = Harness<'static, App>;

    /// Blink, with its list open, in reais.
    fn blink() -> Window {
        let mut harness = window(egui::vec2(1360.0, 860.0), egui::Theme::Light);
        harness.run_steps(4);
        assert!(pretend::asked().is_empty(), "before the list is opened");
        store::save_region(Region::Brazil);
        harness.state_mut().open_shopping();
        harness.run_steps(4);
        harness
    }

    fn says(harness: &Window, [english, portuguese]: [&'static str; 2]) -> bool {
        shows(harness, tr(english, portuguese))
    }

    /// The words of the sum, with the spaces that keep money together.
    const SUM: [&str; 2] = [
        "About R$\u{a0}97 to R$\u{a0}184",
        "Cerca de R$\u{a0}97 a R$\u{a0}184",
    ];

    const DOLLARS: [&str; 2] = [
        "About US$\u{a0}21 to US$\u{a0}49",
        "Cerca de US$\u{a0}21 a US$\u{a0}49",
    ];

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_list_tells_about_what_it_costs_in_the_money_that_is_picked() {
        pretend::forget();
        pretend::serve(Some((200, PRICES)));
        let mut harness = blink();
        assert_eq!(pretend::asked().len(), 1);
        assert!(says(&harness, SUM));
        // The kit has all of it, and is cheaper.
        assert!(says(
            &harness,
            [
                "Cheaper with a kit: Starter kit",
                "Mais barato com um kit: Kit iniciante"
            ]
        ));
        let resistor = tr(
            "1 × Resistor 220 Ω, about R$\u{a0}8 to R$\u{a0}15 · pack\u{a0}of\u{a0}100",
            "1 × Resistor 220 Ω, cerca de R$\u{a0}8 a R$\u{a0}15 · pacote\u{a0}com\u{a0}100",
        );
        assert!(shows(&harness, resistor));
        picture(&mut harness, "shopping-cost.png");

        // In dollars, where the button has no price: it is told.
        harness.get_by_label("US$").click();
        harness.run_steps(4);
        assert!(says(&harness, DOLLARS));
        assert!(says(
            &harness,
            [
                "Prices looked at between November and December 2026. Not counted, for lack of a \
                 price: Push button.",
                "Preços vistos entre novembro e dezembro de 2026. Fora da conta, por falta de \
                 preço: Botão de apertar."
            ]
        ));
        assert_eq!(store::load_region(), Some(Region::World));
        picture(&mut harness, "shopping-cost-dollars.png");

        // Opened again soon, it is not asked for again.
        harness.state_mut().open_shopping();
        harness.run_steps(4);
        assert_eq!(pretend::asked().len(), 0, "asked for again");
        // Another window has the money that was picked in this one.
        let mut harness = window(egui::vec2(1360.0, 860.0), egui::Theme::Light);
        harness.run_steps(4);
        harness.state_mut().open_shopping();
        harness.run_steps(4);
        assert!(shows(&harness, tr(DOLLARS[0], DOLLARS[1])));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_project_that_is_published_tells_what_it_costs_in_its_readme() {
        pretend::forget();
        pretend::serve(Some((200, PRICES)));
        let mut harness = window(egui::vec2(1360.0, 860.0), egui::Theme::Light);
        harness.run_steps(4);
        crate::kept::tests::build(&mut harness);
        harness.run_steps(4);
        // It goes with nobody opening the list.
        assert_eq!(pretend::asked().len(), 1);
        harness.state_mut().github.send_now();
        harness.run_steps(40);
        let github = crate::sharing::tests::github();
        let readme = github.borrow().files("ada/blink-with-a-button").unwrap()["README.md"].clone();
        let line = "\n**What it costs:** about USD 23 to USD 54 (without 1 of the 7 things), \
                    or about BRL 105 to BRL 199 in Brazil, without delivery. \
                    Prices looked at between November and December 2026.\n";
        assert!(readme.contains(line), "{readme}");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_no_prices_the_list_is_as_it_was_and_the_last_ones_read_are_kept() {
        let old = PRICES.replace("2026-1", "2020-1");
        for page in [
            None,
            Some((404, PRICES)),
            Some((200, "<html>")),
            Some((200, "{}")),
            Some((200, old.as_str())),
        ] {
            pretend::forget();
            pretend::serve(page);
            let harness = blink();
            assert_eq!(pretend::asked().len(), 1);
            assert!(
                harness.query_all_by_label("US$").next().is_none(),
                "{page:?}"
            );
            assert!(shows(&harness, "1 × Resistor 220 Ω"), "{page:?}");
        }
        // One that was read is there with no network after it.
        pretend::forget();
        pretend::serve(Some((200, PRICES)));
        assert!(says(&blink(), SUM));
        pretend::serve(None);
        let _ = pretend::asked();
        assert!(says(&blink(), SUM));
        let _ = pretend::asked();
        pretend::forget();
    }
}

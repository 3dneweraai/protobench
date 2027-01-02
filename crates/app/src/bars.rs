//! The bars of the window: the project's at the left, the one of the run in
//! the middle, or at the bottom of a narrow window, and that of the views and
//! the instruments at the right. What is on them is said by each feature, as
//! an [`OnBar`]; here they are put in their places and drawn, and what a
//! window has no room for leaves, by one rule: [`fit`].

use std::{borrow::Cow, ops::Range};

use eframe::egui::{
    self, Color32, Context, Margin, Popup, PopupCloseBehavior, SetOpenCommand, Ui, pos2, vec2,
};

use crate::{
    app::{App, EDGE},
    feature::{self, Feature, Section, Sign},
    text::tr,
    theme::{self, Glass, Tokens},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("bars").bar(&[OnBar::new(MORE, Bar::Views, 35)
    .called(|_| {
        tr(
            "More: what else there is to see",
            "Mais: o que mais há para ver",
        )
    })
    .signed(|_| {
        Sign::Drawn(|painter, middle, ink| {
            for x in [-5.5, 0.0, 5.5] {
                painter.circle_filled(middle + vec2(x, 0.0), 1.6, ink);
            }
        })
    })
    .after_a_line()
    .menu(Menu::new(SIDE, |app, ui, glass, _| app.what_left(ui, glass)).stays())]);

/// The button of what has no room on its bar. It is there when something
/// left.
const MORE: &str = "more";
/// The air around what is in its menu.
const SIDE: i8 = 8;
/// What a button takes of a bar, and a line between two groups of them.
const BUTTON: f32 = 30.0;
const LINE: f32 = 9.0;
/// How tall what is on a bar is, for a finger too.
pub(crate) const TALL: f32 = 34.0;
/// The step at which what is told in words is told in a sign, before the
/// buttons of the bars beside it come any closer.
pub(crate) const IN_A_SIGN: u16 = 5;
/// Between two bars, side by side.
const APART: f32 = 8.0;

/// Which of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Bar {
    /// What is on the bench, and where it is kept. At the left.
    Project,
    /// Running it, and what comes of that. In the middle.
    Run,
    /// What shows over the bench, and what stands around it. At the right.
    Views,
    /// What measures, beside the oscilloscope. It is no bar of the window but
    /// a row in the head of that panel.
    Instruments,
}

/// The windows something is on a bar of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Windows {
    All,
    Wide,
    Narrow,
}

/// When something leaves its bar for want of room: the lower the step, the
/// sooner. Those of the same step leave together.
#[derive(Debug, Clone, Copy)]
struct Leaves {
    step: u16,
    /// Whether it is in the menu of what left. If not, it is in another.
    is_in_more: bool,
}

/// Something on a bar. Most are the button of an action, and have its name,
/// its key, its sign and what it does from there.
#[derive(Debug)]
pub(crate) struct OnBar {
    /// The action it is the button of, or what it is known by here.
    name: &'static str,
    pub(crate) bar: Bar,
    /// Its place on it.
    pub(crate) order: u16,
    windows: Windows,
    leaves: Option<Leaves>,
    /// Whether a line is before it, where there is room for lines.
    line: bool,
    /// Whether it is there too when the bench is only to be looked at.
    is_to_look: bool,
    called: Option<fn(&App) -> &'static str>,
    signed: Option<fn(&App) -> Sign>,
    lit: Option<fn(&App) -> bool>,
    does: Option<fn(&mut App, &Context)>,
    mark: fn(&App, Tokens) -> Option<Color32>,
    menu: Option<Menu>,
    own: Option<Own>,
}

impl OnBar {
    /// The button of the action of this id, in that place of the bar. With no
    /// such action, it says itself what it is called and what it does.
    pub(crate) const fn new(name: &'static str, bar: Bar, order: u16) -> Self {
        Self {
            name,
            bar,
            order,
            windows: Windows::All,
            leaves: None,
            line: false,
            is_to_look: false,
            called: None,
            signed: None,
            lit: None,
            does: None,
            mark: |_, _| None,
            menu: None,
            own: None,
        }
    }

    /// Something that is not a button, and draws itself.
    pub(crate) const fn own(name: &'static str, bar: Bar, order: u16, own: Own) -> Self {
        let mut entry = Self::new(name, bar, order);
        entry.own = Some(own);
        entry
    }

    /// Only in a window that is not narrow.
    pub(crate) const fn when_wide(mut self) -> Self {
        self.windows = Windows::Wide;
        self
    }

    /// Only in a narrow one.
    pub(crate) const fn when_narrow(mut self) -> Self {
        self.windows = Windows::Narrow;
        self
    }

    /// Where there is no room it goes to the menu of what left, at this step:
    /// the lower, the sooner.
    pub(crate) const fn leaves(mut self, step: u16) -> Self {
        self.leaves = Some(Leaves {
            step,
            is_in_more: true,
        });
        self
    }

    /// The same, for what is in another menu once it left: that menu asks
    /// for it by [`App::has_left`].
    pub(crate) const fn leaves_to_another(mut self, step: u16) -> Self {
        self.leaves = Some(Leaves {
            step,
            is_in_more: false,
        });
        self
    }

    /// It begins a group: a line is before it where there is room for one.
    pub(crate) const fn after_a_line(mut self) -> Self {
        self.line = true;
        self
    }

    /// It is there too when the bench is only to be looked at: a project of
    /// someone else, or an older version.
    pub(crate) const fn in_a_visit_too(mut self) -> Self {
        self.is_to_look = true;
        self
    }

    /// What it is called, when that is not the name of the action and its
    /// key.
    pub(crate) const fn called(mut self, called: fn(&App) -> &'static str) -> Self {
        self.called = Some(called);
        self
    }

    /// Its sign, when that is not the one of the action.
    pub(crate) const fn signed(mut self, signed: fn(&App) -> Sign) -> Self {
        self.signed = Some(signed);
        self
    }

    /// When it is lit, if not while the action is on.
    pub(crate) const fn lit(mut self, lit: fn(&App) -> bool) -> Self {
        self.lit = Some(lit);
        self
    }

    /// What a click does, when it is not what the action does. It can always
    /// be clicked, then.
    pub(crate) const fn does(mut self, does: fn(&mut App, &Context)) -> Self {
        self.does = Some(does);
        self
    }

    /// A dot on it, of this color: something is there to be seen.
    pub(crate) const fn mark(mut self, mark: fn(&App, Tokens) -> Option<Color32>) -> Self {
        self.mark = mark;
        self
    }

    /// The menu that opens under it, by a click or by [`App::open_menu`].
    pub(crate) const fn menu(mut self, menu: Menu) -> Self {
        self.menu = Some(menu);
        self
    }

    /// What it is called, as it is said beside the pointer.
    fn name(&self, app: &App) -> Cow<'static, str> {
        if let Some(called) = self.called {
            return called(app).into();
        }
        let Some(action) = feature::action(self.name) else {
            return self.name.into();
        };
        let (name, _) = action.called();
        // A key that is held with others is told in the palette.
        let key = action.shortcut().filter(|key| key.held() == 0);
        key.map_or(name.into(), |key| {
            format!("{name} ({})", key.caps(false).concat()).into()
        })
    }

    fn is_there(&self, is_narrow: bool, is_to_look: bool) -> bool {
        let is_in_window = match self.windows {
            Windows::All => true,
            Windows::Wide => !is_narrow,
            Windows::Narrow => is_narrow,
        };
        is_in_window && (self.is_to_look || !is_to_look)
    }

    fn piece(&self, app: &App, ui: &Ui) -> Piece {
        let own = self.own.as_ref();
        Piece {
            name: self.name,
            bar: self.bar,
            wide: own.map_or(BUTTON, |own| (own.wide)(app, ui)),
            short: own
                .and_then(|own| own.short)
                .map(|(step, wide)| (step, wide(app, ui))),
            line: self.line,
            leaves: self.leaves,
        }
    }
}

/// How wide something on a bar is, now.
type Width = fn(&App, &Ui) -> f32;

/// What draws itself on a bar, and how wide it is.
#[derive(Debug)]
pub(crate) struct Own {
    /// How wide it is. For what grows, how wide it is at least.
    wide: Width,
    /// It is said shorter where there is no room, from this step on, and is
    /// this wide then.
    short: Option<(u16, Width)>,
    /// It has what the others leave of the bar, up to this.
    grows: Option<Width>,
    draw: fn(&mut App, &mut Ui, Place),
}

/// The room something that draws itself was given.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub(crate) glass: Glass,
    pub(crate) wide: f32,
    pub(crate) is_short: bool,
}

impl Own {
    pub(crate) const fn new(wide: Width, draw: fn(&mut App, &mut Ui, Place)) -> Self {
        Self {
            wide,
            short: None,
            grows: None,
            draw,
        }
    }

    pub(crate) const fn short(mut self, step: u16, wide: Width) -> Self {
        self.short = Some((step, wide));
        self
    }

    pub(crate) const fn grows(mut self, most: Width) -> Self {
        self.grows = Some(most);
        self
    }
}

/// What opens under a button.
#[derive(Debug)]
pub(crate) struct Menu {
    margin: i8,
    draw: fn(&mut App, &mut Ui, Glass, Under),
    /// Whether a click in it leaves it open.
    stays: bool,
}

/// The room there is under a button, and how its menu was opened.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Under {
    /// To the end of the window.
    pub(crate) tall: f32,
    /// Only just, and by the keyboard.
    pub(crate) by_key: bool,
}

impl Menu {
    /// Drawn by this, on glass with that margin.
    pub(crate) const fn new(margin: i8, draw: fn(&mut App, &mut Ui, Glass, Under)) -> Self {
        Self {
            margin,
            draw,
            stays: false,
        }
    }

    /// It is only closed by a click outside of it.
    pub(crate) const fn stays(mut self) -> Self {
        self.stays = true;
        self
    }
}

/// What the bars keep.
#[derive(Debug, Default)]
pub(crate) struct Bars {
    /// The menu that was asked for, until it is drawn.
    pub(crate) asked: Option<&'static str>,
    fit: Fit,
    is_to_look: bool,
}

/// How what is on a bar is set: the room between two of them, whether there
/// are lines between the groups, and the margin at the sides.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Air {
    between: f32,
    lines: bool,
    side: i8,
}

const fn air(between: f32, lines: bool, side: i8) -> Air {
    Air {
        between,
        lines,
        side,
    }
}

/// From the most air to none. The last is for a narrow window, where the bar
/// goes across.
const AIRS: [Air; 4] = [
    air(4.0, true, 8),
    air(0.0, true, 8),
    air(0.0, false, 8),
    air(0.0, false, 5),
];
const AIRS_OF_THE_RUN: [Air; 3] = [air(4.0, true, 8), air(4.0, false, 8), air(0.0, false, 5)];

impl Bar {
    fn airs(self, is_narrow: bool) -> &'static [Air] {
        let all: &[Air] = match self {
            Self::Run => &AIRS_OF_THE_RUN,
            Self::Project | Self::Views | Self::Instruments => &AIRS,
        };
        &all[..all.len() - usize::from(!is_narrow)]
    }
}

/// Something on a bar, as far as its room goes.
#[derive(Debug, Clone)]
struct Piece {
    name: &'static str,
    bar: Bar,
    wide: f32,
    short: Option<(u16, f32)>,
    line: bool,
    leaves: Option<Leaves>,
}

impl Piece {
    fn has_left(&self, taken: &[u16]) -> bool {
        self.leaves
            .is_some_and(|leaves| taken.contains(&leaves.step))
    }

    fn wide(&self, taken: &[u16]) -> f32 {
        match self.short {
            Some((step, short)) if taken.contains(&step) => short,
            _ => self.wide,
        }
    }
}

/// How the bars are set in a window.
#[derive(Debug, Clone, Default)]
struct Fit {
    /// The steps that were taken for all of it to have room.
    taken: Vec<u16>,
    /// The air of each bar, and the room that is left on it.
    set: Vec<(Bar, Air, f32)>,
}

impl Fit {
    fn of(&self, bar: Bar) -> (Air, f32) {
        let set = self.set.iter().find(|(of, ..)| *of == bar);
        set.map_or((AIRS[0], 0.0), |(_, air, spare)| (*air, *spare))
    }
}

/// How wide a bar is, with this air and what is still on it.
fn across(pieces: &[Piece], bar: Bar, taken: &[u16], air: Air) -> f32 {
    let of_more = |piece: &&Piece| {
        let is_in_more = piece.leaves.is_some_and(|leaves| leaves.is_in_more);
        is_in_more && piece.has_left(taken)
    };
    let has_more = pieces.iter().any(|piece| of_more(&piece));
    let there = pieces.iter().filter(|piece| {
        piece.bar == bar && !piece.has_left(taken) && (piece.name != MORE || has_more)
    });
    let mut wide = 2.0 * f32::from(air.side);
    for (n, piece) in there.enumerate() {
        if n > 0 {
            wide += air.between;
            if piece.line && air.lines {
                wide += LINE + air.between;
            }
        }
        wide += piece.wide(taken);
    }
    wide
}

/// Puts buttons in rows no wider than this, each row from where the last one
/// ended. The ones between two lines stay in one row while it has room for
/// them. What is told of each is whether a line comes before it.
fn rows(lines: &[bool], whole: f32, between: f32) -> Vec<Range<usize>> {
    let mut rows: Vec<Range<usize>> = Vec::new();
    // Where the row that is being filled ends.
    let mut end = 0.0;
    for (n, line) in lines.iter().enumerate() {
        let next = lines[n + 1..].iter().take_while(|line| !**line);
        let alone = next.fold(BUTTON, |wide, _| wide + between + BUTTON);
        let (gap, needs) = if *line {
            (between + LINE + between, alone)
        } else {
            (between, BUTTON)
        };
        match rows.last_mut() {
            Some(row) if end + gap + needs <= whole => {
                row.end = n + 1;
                end += gap + BUTTON;
            }
            _ => {
                rows.push(n..n + 1);
                end = BUTTON;
            }
        }
    }
    rows
}

/// Puts the bars in a window this wide. The one of the run is in its middle,
/// and the others have what that leaves at each side; in a narrow window each
/// goes across. Side by side, what is told in words is told in a sign before
/// anything else gives. Then what has no room gives up its air, and the steps
/// are taken, from the lowest, each when a bar it makes room on still lacks
/// some. In a narrow window nothing is beside anything, so what turned out not
/// to be needed comes back.
fn fit(whole: f32, is_narrow: bool, pieces: &[Piece]) -> Fit {
    let all = [Bar::Run, Bar::Project, Bar::Views];
    let all = all.map(|bar| (bar, *bar.airs(is_narrow).last().expect("each has some")));
    let room = |bar: Bar, taken: &[u16], run: Air| {
        if is_narrow {
            whole - 2.0 * EDGE
        } else if bar == Bar::Run {
            f32::INFINITY
        } else {
            (whole - across(pieces, Bar::Run, taken, run)) / 2.0 - APART - EDGE
        }
    };
    let has_room = |(bar, tight): (Bar, Air), taken: &[u16], run: Air| {
        let air = if bar == Bar::Run { run } else { tight };
        across(pieces, bar, taken, air) <= room(bar, taken, run)
    };
    let fits = |taken: &[u16], run: Air| all.iter().all(|bar| has_room(*bar, taken, run));
    let is_airy = || {
        all.iter().all(|(bar, _)| {
            let [air, run] = [*bar, Bar::Run].map(|bar| bar.airs(is_narrow)[0]);
            across(pieces, *bar, &[], air) <= room(*bar, &[], run)
        })
    };
    let tight = all[0].1;

    let left = pieces.iter().filter_map(|piece| piece.leaves);
    let short = pieces.iter().filter_map(|piece| piece.short);
    let mut steps: Vec<u16> = left.map(|leaves| leaves.step).collect();
    steps.extend(short.map(|(step, _)| step));
    steps.sort_unstable();
    steps.dedup();
    // What the bar in the middle gives up is room for the ones beside it.
    let makes_room = |step: u16, on: Bar| {
        let is_of = |piece: &Piece| {
            let left = piece.leaves.map(|leaves| leaves.step);
            left == Some(step) || piece.short.is_some_and(|(at, _)| at == step)
        };
        let is_felt = |bar: Bar| bar == on || (bar == Bar::Run && !is_narrow);
        pieces
            .iter()
            .any(|piece| is_of(piece) && is_felt(piece.bar))
    };
    let mut taken: Vec<u16> = Vec::new();
    for step in steps {
        let is_sooner = step == IN_A_SIGN && !is_narrow && !is_airy();
        let lacks = |bar: &(Bar, Air)| !has_room(*bar, &taken, tight);
        let helps = all.iter().any(|bar| lacks(bar) && makes_room(step, bar.0));
        if is_sooner || helps {
            taken.push(step);
        }
    }
    // One that comes back may have been all there was in the menu of what
    // left, whose button then makes room for others.
    let mut before = usize::MAX;
    while is_narrow && taken.len() < before {
        before = taken.len();
        for n in (0..before).rev() {
            let step = taken.remove(n);
            if !fits(&taken, tight) {
                taken.insert(n, step);
            }
        }
    }

    // As much air as there is room for, the bar of the run before the others.
    let mut airs = Bar::Run.airs(is_narrow).iter().copied();
    let run = airs.find(|air| fits(&taken, *air)).unwrap_or(tight);
    let set = all.into_iter().map(|(bar, tight)| {
        let room = room(bar, &taken, run);
        let spare = |air: Air| room - across(pieces, bar, &taken, air);
        let mut airs = bar.airs(is_narrow).iter().copied();
        let air = if bar == Bar::Run {
            run
        } else {
            airs.find(|air| spare(*air) >= 0.0).unwrap_or(tight)
        };
        (bar, air, spare(air))
    });
    let set = set.collect();
    Fit { taken, set }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// Where each button was last drawn, for the tests that press them in a
    /// browser, which sees only a picture.
    static SEEN: std::cell::RefCell<Vec<(&'static str, egui::Pos2)>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

/// Where the middle of that button is, when it shows.
#[cfg(target_arch = "wasm32")]
pub(crate) fn place_of(name: &str) -> Option<egui::Pos2> {
    SEEN.with_borrow(|seen| {
        let button = seen.iter().find(|(seen, _)| *seen == name);
        button.map(|(_, at)| *at)
    })
}

impl App {
    /// Finds how the bars go in the window as it is now, before they are
    /// drawn.
    pub(crate) fn set_bars(&mut self, ui: &Ui) {
        self.set_bars_for(ui, false);
    }

    fn set_bars_for(&mut self, ui: &Ui, is_to_look: bool) {
        let is_narrow = self.is_narrow();
        let there = feature::entries().iter();
        let there = there.filter(|entry| entry.is_there(is_narrow, is_to_look));
        let pieces: Vec<Piece> = there.map(|entry| entry.piece(self, ui)).collect();
        self.bars.fit = fit(self.whole_rect.width(), is_narrow, &pieces);
        #[cfg(target_arch = "wasm32")]
        SEEN.take();
        self.bars.is_to_look = is_to_look;
    }

    /// The bar of the run alone, over a bench that is only to be looked at.
    pub(crate) fn run_alone(&mut self, ui: &mut Ui, glass: Glass) {
        self.set_bars_for(ui, true);
        self.bar(ui, glass, Bar::Run);
    }

    /// Opens the menu of what is known by this on a bar, under its button,
    /// the next time that is drawn.
    pub(crate) fn open_menu(&mut self, name: &'static str) {
        self.bars.asked = Some(name);
    }

    /// Whether this has no room on its bar.
    pub(crate) fn has_left(&self, name: &str) -> bool {
        let leaves = feature::entries()
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.leaves);
        leaves.is_some_and(|leaves| self.bars.fit.taken.contains(&leaves.step))
    }

    /// Whether what it is the button of is there, with the bench as it is.
    fn has(&self, entry: &OnBar) -> bool {
        feature::action(entry.name).is_none_or(|action| (action.there)(self))
    }

    fn is_on_bar(&self, entry: &OnBar) -> bool {
        entry.is_there(self.is_narrow(), self.bars.is_to_look)
            && self.has(entry)
            && !self.has_left(entry.name)
            && (entry.name != MORE || self.left().next().is_some())
    }

    /// What is in the menu of what left, in the order of the bars.
    fn left(&self) -> impl Iterator<Item = &'static OnBar> {
        let (is_narrow, is_to_look) = (self.is_narrow(), self.bars.is_to_look);
        feature::entries().iter().copied().filter(move |entry| {
            let is_in_more = entry.leaves.is_some_and(|leaves| leaves.is_in_more);
            is_in_more
                && entry.is_there(is_narrow, is_to_look)
                && self.has(entry)
                && self.has_left(entry.name)
        })
    }

    /// One of the bars, with what has room on it.
    pub(crate) fn bar(&mut self, ui: &mut Ui, glass: Glass, bar: Bar) {
        let (air, spare) = self.bars.fit.of(bar);
        let there = feature::entries().iter().copied();
        let there: Vec<&OnBar> = there
            .filter(|entry| entry.bar == bar && self.is_on_bar(entry))
            .collect();
        glass.panel(ui, 14, Margin::symmetric(air.side, 6), |ui| {
            ui.horizontal(|ui| {
                ui.set_height(TALL);
                ui.spacing_mut().item_spacing.x = air.between;
                for (n, entry) in there.into_iter().enumerate() {
                    if n > 0 && entry.line && air.lines {
                        theme::divider(ui);
                    }
                    ui.push_id(entry.name, |ui| self.entry(ui, glass, entry, spare));
                }
            });
        });
    }

    /// What measures, from the right, in words where there is room for them.
    pub(crate) fn instruments(&mut self, ui: &mut Ui, in_words: bool) {
        let t = theme::of(ui);
        let entries = feature::entries().iter().rev();
        for entry in entries.filter(|entry| entry.bar == Bar::Instruments) {
            let Some(action) = feature::action(entry.name) else {
                continue;
            };
            let on = entry.lit.unwrap_or(action.on)(self);
            let sign =
                |painter: &egui::Painter, middle, ink| action.sign.paint(painter, middle, ink);
            let button = if in_words {
                let ink = if on { t.accent } else { t.ink };
                theme::button_with(ui, action.called().0, ink, sign)
            } else {
                theme::drawn_button(ui, action.called().0, on, sign)
            };
            let button = button.on_hover_text(entry.name(self));
            #[cfg(target_arch = "wasm32")]
            SEEN.with_borrow_mut(|seen| seen.push((entry.name, button.rect.center())));
            if button.clicked() {
                (action.act)(self, ui.ctx());
            }
        }
    }

    /// The menu of what has no room on the bars.
    fn what_left(&mut self, ui: &mut Ui, glass: Glass) {
        let left: Vec<&'static OnBar> = self.left().collect();
        let lines: Vec<bool> = left.iter().map(|entry| entry.line).collect();
        let whole = self.whole_rect.width() - 2.0 * (EDGE + f32::from(SIDE));
        for row in rows(&lines, whole, ui.spacing().item_spacing.x) {
            ui.horizontal(|ui| {
                for (n, entry) in left[row].iter().enumerate() {
                    if n > 0 && entry.line {
                        theme::divider(ui);
                    }
                    let pressed = ui.push_id(entry.name, |ui| self.entry(ui, glass, entry, 0.0));
                    // What is only turned on and off leaves it open for the
                    // next. Anything else opens where it is, or over it.
                    let action = feature::action(entry.name);
                    let stays = action.is_some_and(|action| action.section == Section::Bench);
                    if pressed.inner && !stays && entry.menu.is_none() {
                        ui.close();
                    }
                }
            });
        }
    }

    /// Draws one of them, and answers whether it was pressed.
    fn entry(&mut self, ui: &mut Ui, glass: Glass, entry: &'static OnBar, spare: f32) -> bool {
        if let Some(own) = &entry.own {
            let taken = &self.bars.fit.taken;
            let short = own.short.filter(|(step, _)| taken.contains(step));
            let least = short.map_or(own.wide, |(_, wide)| wide)(self, ui);
            let wide = own.grows.map_or(least, |most| {
                // Where not even the least has room, it has what there is.
                let room = least + spare;
                room.min(most(self, ui).max(least)).max(40.0)
            });
            let place = Place {
                glass,
                wide,
                is_short: short.is_some(),
            };
            (own.draw)(self, ui, place);
            return false;
        }
        let action = feature::action(entry.name);
        let name = entry.name(self);
        let sign = entry.signed.map(|signed| signed(self));
        let sign = sign.or(action.map(|action| action.sign));
        let on = entry.lit.or(action.map(|action| action.on));
        let on = on.is_some_and(|on| on(self));
        let does = entry.does.or(action.map(|action| action.act));
        let stops = action.filter(|_| entry.does.is_none());
        let is_stopped = stops.is_some_and(|action| (action.stop)(self).is_some());
        let button = ui.add_enabled_ui(!is_stopped, |ui| {
            theme::bar_button(ui, vec2(BUTTON, TALL), &name, on, |painter, middle, ink| {
                if let Some(sign) = sign {
                    sign.paint(painter, middle, ink);
                }
            })
        });
        let button = button.inner;
        #[cfg(target_arch = "wasm32")]
        SEEN.with_borrow_mut(|seen| seen.push((entry.name, button.rect.center())));
        if let Some(ink) = (entry.mark)(self, theme::of(ui)) {
            let at = pos2(button.rect.right() - 7.0, button.rect.top() + 9.0);
            ui.painter().circle_filled(at, 3.0, ink);
        }
        if button.clicked()
            && let Some(does) = does
        {
            does(self, ui.ctx());
        }
        let Some(menu) = &entry.menu else {
            return button.clicked();
        };
        // Asked for from the palette, it opens as if it was pressed.
        let asked = self.bars.asked.take_if(|asked| *asked == entry.name);
        let asked = asked.is_some() || button.clicked();
        // From under the bar to the end of the window.
        let below = self.whole_rect.bottom() - button.rect.bottom() - 12.0;
        let under = Under {
            tall: (below - 2.0 * f32::from(menu.margin) - EDGE).max(120.0),
            by_key: asked && !ui.input(|i| i.pointer.any_released()),
        };
        let mut popup = Popup::menu(&button)
            .open_memory(asked.then_some(SetOpenCommand::Toggle))
            .gap(12.0)
            .frame(egui::Frame::NONE);
        if menu.stays {
            popup = popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        }
        popup.show(|ui| {
            glass.panel(ui, 14, menu.margin, |ui| {
                (menu.draw)(self, ui, glass, under);
            });
        });
        button.clicked()
    }
}

// A test runner on a pull request may have no GPU, so the ones that open a
// window wait to be asked for, like the others that do.
#[cfg(test)]
pub(crate) mod tests {
    use eframe::egui::{Rect, Theme};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{
        app::tests::{picture, window},
        text::{self, Language},
    };

    type Window = Harness<'static, App>;

    const ALL: [Bar; 3] = [Bar::Project, Bar::Run, Bar::Views];

    fn more() -> &'static str {
        tr(
            "More: what else there is to see",
            "Mais: o que mais há para ver",
        )
    }

    /// Presses the button of a bar that is called so, in the menu of what
    /// left when it has no room.
    pub(crate) fn press(harness: &mut Window, name: &str) {
        if harness.query_by_label(name).is_none() {
            harness.get_by_label(more()).click();
            harness.run_steps(3);
        }
        harness.get_by_label(name).click();
        harness.run_steps(3);
    }

    /// Where each bar is.
    fn places(harness: &Window) -> [Rect; 3] {
        let panels = &harness.state().panels;
        [panels[0], panels[1], panels[2]]
    }

    fn piece(name: &'static str, bar: Bar, wide: f32) -> Piece {
        Piece {
            name,
            bar,
            wide,
            short: None,
            line: false,
            leaves: None,
        }
    }

    fn leaving(name: &'static str, bar: Bar, step: u16) -> Piece {
        let is_in_more = true;
        Piece {
            leaves: Some(Leaves { step, is_in_more }),
            ..piece(name, bar, BUTTON)
        }
    }

    #[test]
    fn what_left_goes_in_as_many_rows_as_the_window_asks_for() {
        // Three, a line, and five more, 8 apart.
        let lines = [false, false, false, true, false, false, false, false];
        let ends = |lines: &[bool], whole: f32| -> Vec<usize> {
            let rows = rows(lines, whole, 8.0);
            rows.into_iter().map(|row| row.end).collect()
        };
        let set = |whole: f32| ends(&lines, whole);
        assert_eq!(set(313.0), [8]);
        // Each group whole in a row of its own, and only then in pieces.
        assert_eq!(set(312.0), [3, 8]);
        assert_eq!(set(182.0), [3, 8]);
        assert_eq!(set(181.0), [3, 7, 8]);
        assert_eq!(ends(&[], 300.0), [0; 0]);
        // The first of all has no line to be drawn.
        assert_eq!(ends(&[true, false], 68.0), [2]);
    }

    #[test]
    fn what_has_no_room_leaves_from_the_lowest_step_and_no_more_than_has_to() {
        let mut run = piece("run", Bar::Run, 200.0);
        run.short = Some((5, 160.0));
        let pieces = [
            run,
            piece("name", Bar::Project, 100.0),
            leaving("list", Bar::Project, 10),
            piece(MORE, Bar::Views, BUTTON),
            piece("undo", Bar::Views, BUTTON),
            leaving("search", Bar::Views, 40),
            leaving("labels", Bar::Views, 20),
        ];
        let taken = |whole: f32| fit(whole, false, &pieces).taken;
        assert_eq!(taken(1000.0), [0; 0]);
        let mut seen: Vec<Vec<u16>> = Vec::new();
        for whole in (300_u16..1000).rev().map(f32::from) {
            let now = taken(whole);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        // The one in the middle gets shorter before anything leaves, and
        // that is not undone by what leaves after.
        let all = [5, 10, 20, 40];
        let in_order: Vec<&[u16]> = (0..=all.len()).map(|n| &all[..n]).collect();
        assert_eq!(seen, in_order);
        // The least of all is what is left where nothing fits.
        assert_eq!(taken(100.0), [5, 10, 20, 40]);
    }

    #[test]
    fn words_become_a_sign_before_the_buttons_come_closer() {
        let mut run = piece("run", Bar::Run, 200.0);
        run.short = Some((IN_A_SIGN, 160.0));
        let mut name = piece("name", Bar::Project, 150.0);
        name.short = Some((7, 100.0));
        let pieces = [run, name, piece("new", Bar::Project, BUTTON)];
        let whole = |air: f32| 216.0 + 2.0 * (16.0 + 180.0 + air + APART + EDGE);
        let set = |whole: f32| {
            let set = fit(whole, false, &pieces);
            (set.of(Bar::Project).0, set.taken)
        };
        assert_eq!(set(whole(4.0)), (AIRS[0], vec![]));
        assert_eq!(set(whole(4.0) - 1.0), (AIRS[0], vec![IN_A_SIGN]));
        // Then the air goes, and only then the words under the name.
        assert_eq!(set(whole(4.0) - 41.0), (AIRS[1], vec![IN_A_SIGN]));
        assert_eq!(set(whole(0.0) - 41.0).1, [IN_A_SIGN, 7]);
    }

    #[test]
    fn on_a_phone_nothing_leaves_a_bar_for_what_another_lacks() {
        // The speeds have no room, and all of the rest does, with none to
        // spare for the button of what left.
        let mut speeds = piece("speeds", Bar::Run, 300.0);
        speeds.short = Some((50, 50.0));
        let pieces = [
            speeds,
            leaving("board", Bar::Run, 30),
            leaving("shopping", Bar::Project, 10),
            leaving("search", Bar::Views, 40),
            leaving("labels", Bar::Views, 20),
            piece(MORE, Bar::Views, BUTTON),
            piece("undo", Bar::Views, 210.0),
        ];
        assert_eq!(fit(300.0, true, &pieces).taken, [50]);
    }

    #[test]
    fn a_step_that_makes_no_room_is_not_taken() {
        // Only the bar at the left is too long: what is on the other stays.
        let pieces = [
            piece("run", Bar::Run, 200.0),
            piece("name", Bar::Project, 180.0),
            leaving("search", Bar::Views, 10),
            leaving("new", Bar::Project, 20),
            piece(MORE, Bar::Views, BUTTON),
        ];
        assert_eq!(fit(1000.0, false, &pieces).taken, [0; 0]);
        assert_eq!(fit(655.0, false, &pieces).taken, [20]);
    }

    #[test]
    fn the_button_of_what_left_is_there_when_something_did() {
        let pieces = [
            leaving("search", Bar::Views, 10),
            piece(MORE, Bar::Views, BUTTON),
        ];
        let air = AIRS[2];
        let sides = 2.0 * f32::from(air.side);
        let wide = |taken: &[u16]| across(&pieces, Bar::Views, taken, air) - sides;
        assert!((wide(&[]) - BUTTON).abs() < 0.01);
        assert!((wide(&[10]) - BUTTON).abs() < 0.01);
        // What is in another menu asks for none.
        let mut elsewhere = pieces.clone();
        elsewhere[0].leaves = Some(Leaves {
            step: 10,
            is_in_more: false,
        });
        assert!((across(&elsewhere, Bar::Views, &[10], air) - sides).abs() < 0.01);
    }

    #[test]
    fn every_button_has_a_place_of_its_own_and_an_action_or_a_name() {
        for windows in [Windows::Wide, Windows::Narrow] {
            let is_there = |entry: &&&OnBar| [Windows::All, windows].contains(&entry.windows);
            let there: Vec<_> = feature::entries().iter().filter(is_there).collect();
            for (n, entry) in there.iter().enumerate() {
                let place = |entry: &OnBar| (entry.bar, entry.order);
                let same =
                    |other: &&&&OnBar| other.name == entry.name || place(other) == place(entry);
                let other = there[..n].iter().find(same).map(|other| other.name);
                assert_eq!(other, None, "{} has its name or its place", entry.name);
            }
        }
        for entry in feature::entries() {
            let action = feature::action(entry.name);
            let is_called = action.is_some() || entry.called.is_some();
            let has_sign = action.is_some() || entry.signed.is_some();
            let does = action.is_some() || entry.does.is_some() || entry.menu.is_some();
            let is_whole = is_called && has_sign && does;
            assert!(entry.own.is_some() || is_whole, "{}", entry.name);
        }
    }

    #[test]
    fn the_sound_and_what_runs_and_stops_the_bench_never_leave() {
        for name in ["sound", "run", "restart"] {
            let there: Vec<_> = feature::entries()
                .iter()
                .filter(|entry| entry.name == name)
                .collect();
            assert!(!there.is_empty(), "{name}");
            for entry in there {
                assert!(entry.leaves.is_none(), "{name} can leave");
                assert_eq!(entry.windows, Windows::All, "{name}");
            }
        }
    }

    #[test]
    fn nothing_with_a_menu_of_its_own_goes_in_the_menu_of_what_left() {
        for entry in feature::entries() {
            let is_in_more = entry.leaves.is_some_and(|leaves| leaves.is_in_more);
            let has_menu = entry.menu.is_some();
            assert!(!(is_in_more && has_menu), "{} would not open", entry.name);
        }
    }

    /// Nothing on a bar is out of it or lower than a finger needs, and no bar
    /// is out of the window or over another.
    fn all_is_in_place(harness: &Window, tag: &str) {
        let whole = harness.ctx.content_rect();
        let bars = places(harness);
        for (n, bar) in bars.iter().enumerate() {
            let is_in = bar.left() >= EDGE - 0.5 && bar.right() <= whole.right() - EDGE + 0.5;
            assert!(is_in, "{tag}: {:?} is at {bar:?}", ALL[n]);
            let over = bars[..n].iter().find(|other| other.intersects(*bar));
            assert_eq!(over, None, "{tag}: {:?} is over another", ALL[n]);
        }
        let app = harness.state();
        for entry in feature::entries()
            .iter()
            .filter(|entry| ALL.contains(&entry.bar) && app.is_on_bar(entry))
        {
            if entry.own.is_some() {
                continue;
            }
            let name = entry.name(app);
            let button = harness.get_by_label(&name).rect();
            let bar = bars[ALL.iter().position(|bar| *bar == entry.bar).unwrap()];
            assert!(
                bar.contains_rect(button),
                "{tag}: {name} {button:?} {bar:?}"
            );
            assert!(button.height() >= 32.0, "{tag}: {name} {button:?}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_bars_are_whole_in_a_window_of_any_width_and_in_either_language() {
        let system = text::language();
        let wides = [
            320.0, 360.0, 390.0, 440.0, 600.0, 819.0, 820.0, 900.0, 1000.0, 1100.0, 1180.0, 1240.0,
            1280.0, 1360.0, 1440.0, 1920.0,
        ];
        for language in Language::ALL {
            text::speak(language);
            for (n, wide) in wides.into_iter().enumerate() {
                let theme = if n % 2 == 0 {
                    Theme::Light
                } else {
                    Theme::Dark
                };
                let mut harness = window(vec2(wide, 760.0), theme);
                harness.run_steps(4);
                let tag = format!("{wide}-{}", language.code());
                all_is_in_place(&harness, &tag);
                let before = places(&harness);
                picture(&mut harness, &format!("bars-{tag}.png"));
                // The pace it really goes at moves nothing.
                harness.state_mut().sim.reached = Some(0.5);
                harness.run_steps(3);
                assert_eq!(places(&harness), before, "{tag}");
                // Nor does a name longer than there is room for.
                let long = "A night light that comes on in the dark, by an assistant";
                long.clone_into(&mut harness.state_mut().sim.opened.project.name);
                harness.run_steps(3);
                all_is_in_place(&harness, &tag);
            }
        }
        text::speak(system);
    }

    /// In the order the brief of the bars asks for: the shopping list, then
    /// the schematic, then the board, then what searches everything. The
    /// count of problems and the sound never leave.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_leaves_as_the_window_narrows_leaves_in_its_order() {
        const ORDER: [&str; 4] = ["shopping", "schematic", "board", "palette"];
        let mut harness = window(vec2(1500.0, 760.0), Theme::Dark);
        let mut most = 0;
        for wide in (830_u16..1500).rev().step_by(15).map(f32::from) {
            harness.set_size(vec2(wide, 760.0));
            harness.run_steps(2);
            let app = harness.state();
            let left = ORDER.map(|name| app.has_left(name));
            assert!(left.is_sorted_by(|a, b| a >= b), "{wide}: {left:?}");
            assert!(!app.has_left("problems"));
            let sound = tr("Turn the sound off", "Desligar o som");
            assert!(harness.query_by_label(sound).is_some(), "{wide}");
            most = most.max(left.iter().filter(|left| **left).count());
            all_is_in_place(&harness, &wide.to_string());
        }
        assert_eq!(most, ORDER.len(), "not all of them ever left");
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_left_is_in_a_menu_that_stays_for_the_next_one() {
        let search = tr("Search everything (Ctrl+K)", "Buscar tudo (Ctrl+K)");
        let labels = tr("Labels (L)", "Legendas (L)");
        for (size, name) in [(vec2(1000.0, 760.0), "1000"), (vec2(320.0, 640.0), "320")] {
            let mut harness = window(size, Theme::Light);
            harness.run_steps(4);
            assert!(harness.query_by_label(labels).is_none(), "{name}");
            let shown = harness.state().shown.labels;
            press(&mut harness, labels);
            assert_ne!(harness.state().shown.labels, shown);
            // It stays, for the next one.
            assert!(harness.query_by_label(labels).is_some());
            assert!(harness.query_by_label(search).is_some());
            picture(&mut harness, &format!("bars-more-{name}.png"));
            // All of it is in the window, to be pressed.
            let app = harness.state();
            for entry in app.left() {
                let at = harness.get_by_label(&entry.name(app)).rect();
                let is_in = at.left() >= EDGE && at.right() <= size.x - EDGE;
                assert!(is_in, "{name}: {} is at {at:?}", entry.name);
            }
            // A panel is not opened under it.
            press(&mut harness, tr("Schematic (S)", "Esquemático (S)"));
            assert!(harness.query_by_label(labels).is_none(), "{name}");
            picture(&mut harness, &format!("bars-more-gone-{name}.png"));
        }
        // With room for all of it there is no such button.
        let mut harness = window(vec2(1440.0, 760.0), Theme::Light);
        harness.run_steps(4);
        assert!(harness.query_by_label(more()).is_none());
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_speeds_are_under_one_button_on_a_phone() {
        for wide in [390.0, 320.0] {
            let mut harness = window(vec2(wide, 640.0), Theme::Dark);
            harness.run_steps(4);
            let speed = tr("Speed:", "Velocidade:");
            press(&mut harness, &format!("{speed} 1×"));
            picture(&mut harness, &format!("bars-speeds-{wide}.png"));
            // The five of them are off the edges of the window.
            for name in ["1/100×", "4×"] {
                let at = harness.get_by_label(name).rect();
                assert!(at.left() > EDGE && at.right() < wide - EDGE, "{at:?}");
            }
            harness.get_by_label("1/10×").click();
            harness.run_steps(3);
            assert!((harness.state().sim.speed - 0.1).abs() < 1e-9);
            assert!(harness.query_by_label(&format!("{speed} 1/10×")).is_some());
        }
    }
}

//! What each end of each part is, before anything has a place: joined to
//! others by a wire, or marked with a sign.

use std::collections::BTreeSet;

use protobench_project::{Board, Kind, NetKind, Netlist, Project};

use crate::{
    PinOf, Sign, Tone,
    cluster::{self, LONG},
    look::{self, Look, Outline, Tip},
    size::{LABEL, PIN, up, width, wrap},
};

/// A project about to be drawn.
#[derive(Debug)]
pub(crate) struct Draft<'a> {
    pub(crate) board: Board,
    pub(crate) netlist: &'a Netlist,
    /// The kind of each part.
    pub(crate) kinds: Vec<Kind>,
    /// What is written beside each part, line by line.
    labels: Vec<Vec<Line>>,
    /// The nets told by name, with no wire.
    named: &'a BTreeSet<usize>,
    /// The end of each leg of each part.
    ends: Vec<Vec<End>>,
    /// Whose symbols it is drawn with.
    pub(crate) look: Look<'a>,
}

/// A line of what is written beside a part.
pub(crate) type Line = (String, Tone);

/// The end of a leg.
#[derive(Debug, Clone, Copy)]
pub(crate) struct End {
    pub(crate) net: usize,
    /// What it is marked with, unless a wire goes to it.
    pub(crate) sign: Option<Sign>,
}

impl End {
    /// Its net, when a wire goes to it.
    pub(crate) fn wired(self) -> Option<usize> {
        self.sign.is_none().then_some(self.net)
    }

    pub(crate) fn is(self, sign: Sign) -> bool {
        self.sign == Some(sign)
    }
}

impl<'a> Draft<'a> {
    pub(crate) fn new(
        project: &Project,
        netlist: &'a Netlist,
        named: &'a BTreeSet<usize>,
        value: &dyn Fn(Kind) -> String,
        look: Look<'a>,
    ) -> Self {
        let label = |part: &protobench_project::Part| {
            let mut lines: Vec<Line> = match &part.name {
                Some(name) => wrap(name),
                None => vec![part.id.clone()],
            }
            .into_iter()
            .map(|line| (line, Tone::Strong))
            .collect();
            let value = value(part.kind);
            if !value.is_empty() {
                lines.push((value, Tone::Faint));
            }
            lines
        };
        let mut draft = Self {
            board: project.board,
            netlist,
            kinds: project.parts.iter().map(|part| part.kind).collect(),
            labels: project.parts.iter().map(label).collect(),
            named,
            ends: Vec::new(),
            look,
        };
        let ends = |(part, kind): (usize, &Kind)| {
            let legs = 0..kind.legs().len();
            let nets = legs.filter_map(|leg| netlist.of_leg(part, leg));
            let end = |net| End {
                net,
                sign: draft.sign(net),
            };
            nets.map(end).collect()
        };
        draft.ends = draft.kinds.iter().enumerate().map(ends).collect();
        draft
    }

    /// What marks a net, unless it is joined by wires.
    pub(crate) fn sign(&self, net: usize) -> Option<Sign> {
        match self.netlist.nets()[net].kind {
            NetKind::Ground => Some(Sign::Ground),
            NetKind::Supply => Some(Sign::Supply),
            NetKind::Open => Some(Sign::Open),
            NetKind::Signal => self.named.contains(&net).then_some(Sign::Name),
        }
    }

    pub(crate) fn name(&self, net: usize) -> &str {
        &self.netlist.nets()[net].name
    }

    pub(crate) fn ends(&self, part: usize) -> &[End] {
        &self.ends[part]
    }

    /// Whether a part has only two legs, and goes along a line.
    pub(crate) fn is_plain(&self, part: usize) -> bool {
        self.ends[part].len() == 2
    }

    pub(crate) fn label(&self, part: usize) -> &[Line] {
        &self.labels[part]
    }

    /// How wide what is written beside a part is, one line over another.
    pub(crate) fn label_width(&self, part: usize) -> f64 {
        let wide = |(line, _): &Line| self.width(line, LABEL);
        self.labels[part].iter().map(wide).fold(0.0, f64::max)
    }

    /// The same, for over a part that lies: a short name and its value go in
    /// one line.
    pub(crate) fn label_over(&self, part: usize) -> Vec<&[Line]> {
        let label = self.label(part);
        match label {
            [(name, _), _] if name.chars().count() <= 6 => vec![label],
            _ => label.chunks(1).collect(),
        }
    }

    /// How much a sign takes at the side of a pin.
    pub(crate) fn beside(&self, end: End) -> f64 {
        if let Look::Kicad { .. } = self.look {
            return look::beside(end.sign, self.name(end.net));
        }
        match end.sign {
            Some(Sign::Ground | Sign::Supply) => 2.0,
            Some(Sign::Open) => 0.5,
            Some(Sign::Name) => width(self.name(end.net), PIN) + 2.4,
            None => 0.0,
        }
    }

    /// How far from the pin of a part of KiCad its sign is.
    pub(crate) fn stub(&self, part: usize, outline: &Outline, tip: &Tip) -> i32 {
        let end = |of| match of {
            Some(PinOf::Leg(leg)) => self.ends(part).get(leg),
            _ => None,
        };
        match (end(tip.of), end(outline.under(tip))) {
            (Some(own), Some(under)) => look::stub(own.sign, under.sign, self.name(under.net)),
            _ => 0,
        }
    }

    /// How far from the end of a part that hangs its sign is.
    pub(crate) fn past(&self, part: usize, end: End) -> i32 {
        let is_past = self.outline(part).is_some_and(Outline::is_past);
        i32::from(is_past && end.is(Sign::Name))
    }

    /// How much a sign takes over or under the end of a pin that faces it.
    pub(crate) fn beyond(&self, end: End) -> i32 {
        if let Look::Kicad { .. } = self.look {
            return look::beyond(end.sign, self.name(end.net));
        }
        match end.sign {
            Some(Sign::Ground) => 2,
            Some(Sign::Supply | Sign::Name) => 3,
            Some(Sign::Open) | None => 1,
        }
    }

    /// How far to each side of a pin that faces up or down its sign goes.
    pub(crate) fn half(&self, end: End) -> f64 {
        match self.look {
            Look::Kicad { .. } => look::half(end),
            Look::Own if end.is(Sign::Name) => self.beside(end) / 2.0,
            Look::Own => 1.0,
        }
    }

    /// How much a sign at the side of a pin takes over its row.
    pub(crate) fn over(&self, sign: Option<Sign>) -> i32 {
        match (self.look, sign) {
            (_, Some(Sign::Open) | None) | (Look::Own, Some(Sign::Ground)) => 0,
            (Look::Own, Some(Sign::Supply)) => 3,
            (_, Some(_)) => 1,
        }
    }

    /// How much a sign at the side of a pin takes under its row.
    pub(crate) fn under(&self, sign: Option<Sign>) -> i32 {
        match (self.look, sign) {
            (_, Some(Sign::Open) | None) | (Look::Own, Some(Sign::Supply)) => 0,
            (Look::Own, Some(Sign::Ground)) => 2,
            (_, Some(_)) => 1,
        }
    }

    /// The symbol KiCad has for a part, when it is drawn with those.
    pub(crate) fn outline(&self, part: usize) -> Option<&'a Outline> {
        match self.look {
            Look::Kicad { parts, .. } => parts.get(part),
            Look::Own => None,
        }
    }

    /// How long a part of two legs is, from one end to the other.
    pub(crate) fn long(&self, part: usize) -> i32 {
        self.outline(part).map_or(LONG, Outline::long)
    }

    /// How far to each side of its line a part of two legs goes: over and
    /// under it when it lies, and to the left and right when it stands.
    pub(crate) fn girth(&self, part: usize, is_lying: bool) -> (f64, f64) {
        let own = || cluster::girth(self.kinds[part]);
        self.outline(part)
            .map_or_else(own, |outline| outline.girth(is_lying))
    }

    /// From the line of a part that stands to what is written at its side.
    pub(crate) fn aside(&self, part: usize) -> f64 {
        self.girth(part, false).1.max(0.9) + 0.5
    }

    /// The room a part that stands by itself takes on its left.
    pub(crate) fn before(&self, part: usize) -> i32 {
        up(self.girth(part, false).0).max(3)
    }

    /// How wide a text is.
    pub(crate) fn width(&self, text: &str, size: f64) -> f64 {
        match self.look {
            Look::Own => width(text, size),
            Look::Kicad { .. } => look::width(text),
        }
    }
}

//! The way from a program back to what a person wrote: which line each
//! instruction came from, where a line begins, what the functions and the
//! variables are called and where they are.
//!
//! What is optimized is not in order, and what a line says may be in many
//! places, or in none. So a line is found by the function it is in, with what
//! was put inside it from others counted as the line that calls them: the
//! person sees the lines of the file they wrote, whatever was made of them.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

use super::kinds::Kind;
#[cfg(not(target_arch = "wasm32"))]
use super::{
    dwarf::{self, Dwarf, Entry, tag},
    elf::Elf,
    kinds::Kinds,
};

/// Where a variable is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Space {
    /// Among the registers and the RAM.
    Ram(u16),
    Flash(u16),
    Eeprom(u16),
    /// Nowhere: it never changes, and the program has the number in it.
    Constant(i64),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Variable {
    pub(crate) name: String,
    /// The function it is static in, when it is in one.
    pub(crate) of: Option<String>,
    pub(crate) space: Space,
    pub(crate) kind: Kind,
    /// Whether it is in the file the person wrote.
    pub(crate) mine: bool,
}

/// A function, or a copy of one that was put inside another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub(crate) name: String,
    /// The one it was put inside of.
    pub(crate) inside: Option<usize>,
    pub(crate) mine: bool,
    /// Where its instructions are, in bytes.
    pub(crate) ranges: Vec<(u16, u16)>,
}

/// A stretch of the instructions of a function that came from one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) at: u16,
    pub(crate) end: u16,
    pub(crate) line: u32,
    pub(crate) scope: usize,
    /// Where the line begins, to stop before it; nothing when this is only a
    /// part of it that was done ahead of its time.
    pub(crate) stop: Option<u16>,
}

/// Where the way back from a function is, from an address on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) at: u16,
    pub(crate) end: u16,
    pub(crate) by_y: bool,
    pub(crate) above: u16,
    pub(crate) kept: Option<(u16, u16)>,
}

/// What is known of a program besides itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Map {
    pub(crate) scopes: Vec<Scope>,
    /// By where they begin.
    pub(crate) runs: Vec<Run>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) variables: Vec<Variable>,
    /// Names of the person's file that are nowhere in the memory: the
    /// compiler keeps them in registers, or did without them.
    pub(crate) gone: Vec<String>,
    /// The names of places in the program, by where they are.
    pub(crate) labels: Vec<(u16, String)>,
    /// Bytes of flash the program takes, bytes of RAM its variables take, and
    /// where they end.
    pub(crate) flash: u32,
    pub(crate) ram: u32,
    pub(crate) variables_end: u16,
}

/// Where the program is, for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The function: of the person's file when it is inside one, else the
    /// one the instruction is in.
    pub(crate) function: Option<String>,
    pub(crate) line: Option<u32>,
    pub(crate) scope: Option<usize>,
}

impl Map {
    /// Reads what the toolchain left with the program, for the source named
    /// `mine`.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn read(file: &[u8], mine: &str) -> Option<Self> {
        let elf = Elf::read(file)?;
        let dwarf = dwarf::read(&elf, mine);
        let mut map = Self::default();
        (map.flash, map.ram) = elf.sizes();
        map.variables_end = u16::try_from(elf.end_of_variables()).ok()?;
        let called = map.take_scopes(&dwarf);
        map.take_runs(&dwarf, &called);
        map.take_frames(&dwarf);
        map.take_variables(&dwarf);
        map.take_symbols(&elf);
        Some(map)
    }

    /// The functions, and for each the line that calls it, when it was put
    /// inside another.
    #[cfg(not(target_arch = "wasm32"))]
    fn take_scopes(&mut self, dwarf: &Dwarf<'_>) -> Vec<Option<u32>> {
        let index = index(dwarf);
        let mut called = Vec::new();
        // The entries this one is inside of: how deep, and which scope.
        let mut open: Vec<(usize, usize)> = Vec::new();
        for entry in &dwarf.entries {
            while open.last().is_some_and(|(depth, _)| *depth >= entry.depth) {
                open.pop();
            }
            if !matches!(entry.tag, tag::FUNCTION | tag::INLINED) || entry.ranges.is_empty() {
                continue;
            }
            let said = said_in_full(entry, dwarf, &index);
            let ranges = entry.ranges.iter().filter_map(|&(from, to)| {
                let from = u16::try_from(from).ok()?;
                Some((from, u16::try_from(to).ok()?))
            });
            let scope = Scope {
                name: said.name.unwrap_or("?").to_owned(),
                inside: open.last().map(|(_, scope)| *scope),
                mine: said.mine,
                ranges: ranges.collect(),
            };
            // A function that is not put inside another begins anew.
            let scope = if entry.tag == tag::FUNCTION {
                Scope {
                    inside: None,
                    ..scope
                }
            } else {
                scope
            };
            open.push((entry.depth, self.scopes.len()));
            self.scopes.push(scope);
            called.push(entry.called);
        }
        called
    }

    /// Which line each stretch of each function of the person came from.
    #[cfg(not(target_arch = "wasm32"))]
    fn take_runs(&mut self, dwarf: &Dwarf<'_>, called: &[Option<u32>]) {
        let mut edges: Vec<u16> = dwarf
            .rows
            .iter()
            .filter_map(|row| u16::try_from(row.at).ok())
            .chain(self.scopes.iter().flat_map(|scope| {
                let ends = scope.ranges.iter();
                ends.flat_map(|(from, to)| [*from, *to])
            }))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        for scope in 0..self.scopes.len() {
            if !self.scopes[scope].mine {
                continue;
            }
            let inside: Vec<usize> = (0..self.scopes.len())
                .filter(|n| self.scopes[*n].inside == Some(scope))
                .collect();
            let mut runs: Vec<Run> = Vec::new();
            for &(from, to) in &self.scopes[scope].ranges {
                let mut last = None;
                let within = edges.partition_point(|at| *at < from);
                let starts = edges[within..].iter().take_while(|at| **at < to);
                for &at in std::iter::once(&from).chain(starts.filter(|at| **at != from)) {
                    let put = inside.iter().find(|n| self.scopes[**n].has(at));
                    let row = row_at(dwarf, at);
                    let (line, begins) = if let Some(put) = put {
                        // It begins where what it calls does.
                        (called[*put], true)
                    } else {
                        (row.and_then(|row| row.0), row.is_some_and(|row| row.1))
                    };
                    // What says no line of the file goes with what is before.
                    let Some(line) = line.filter(|line| *line > 0).or(last) else {
                        continue;
                    };
                    let stop = begins.then_some(at);
                    match runs.last_mut() {
                        Some(run) if last == Some(line) => run.stop = run.stop.or(stop),
                        before => {
                            if let Some(before) = before
                                && last.is_some()
                            {
                                before.end = at;
                            }
                            runs.push(Run {
                                at,
                                end: to,
                                line,
                                scope,
                                stop,
                            });
                        }
                    }
                    last = Some(line);
                }
            }
            ahead_of_their_time(&mut runs);
            self.runs.extend(runs);
        }
        self.runs.sort_by_key(|run| (run.at, run.scope));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn take_frames(&mut self, dwarf: &Dwarf<'_>) {
        let frames = dwarf.frames.iter().filter_map(|frame| {
            Some(Frame {
                at: u16::try_from(frame.at).ok()?,
                end: u16::try_from(frame.end).ok()?,
                by_y: frame.by_y,
                above: frame.above,
                kept: frame.kept,
            })
        });
        self.frames.extend(frames);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn take_variables(&mut self, dwarf: &Dwarf<'_>) {
        let index = index(dwarf);
        let mut kinds = Kinds::new(dwarf, &index);
        let mut open: Vec<(usize, &str)> = Vec::new();
        for entry in &dwarf.entries {
            while open.last().is_some_and(|(depth, _)| *depth >= entry.depth) {
                open.pop();
            }
            if matches!(entry.tag, tag::FUNCTION | tag::INLINED) {
                let said = said_in_full(entry, dwarf, &index);
                open.push((entry.depth, said.name.unwrap_or("?")));
                continue;
            }
            if !matches!(entry.tag, tag::VARIABLE | tag::PARAMETER) {
                continue;
            }
            let said = said_in_full(entry, dwarf, &index);
            let Some(name) = said.name else {
                continue;
            };
            // Two underscores are of the compiler, wherever it says it is.
            let mine = said.mine && !name.starts_with("__");
            let place = entry.location.and_then(place);
            let constant = entry.constant.filter(|_| entry.tag == tag::VARIABLE);
            let Some(space) = place.or(constant.map(Space::Constant)) else {
                if mine {
                    self.gone.push(name.to_owned());
                }
                continue;
            };
            // The registers of the chip have a place of their own to show.
            if matches!(space, Space::Ram(at) if at < 0x100) {
                continue;
            }
            self.variables.push(Variable {
                name: name.to_owned(),
                of: open.last().map(|(_, name)| (*name).to_owned()),
                space,
                kind: said.kind.map_or(Kind::Bytes(1), |at| kinds.of(at)),
                mine,
            });
        }
        // The same one may be told more than once: where it is, and in each
        // copy of the function it is in. And what is a constant in one copy
        // may be somewhere in another.
        let is_somewhere = |v: &Variable| !matches!(v.space, Space::Constant(_));
        self.variables.sort_by(|a, b| {
            (&a.name, &a.of, !is_somewhere(a)).cmp(&(&b.name, &b.of, !is_somewhere(b)))
        });
        self.variables.dedup_by(|b, a| {
            a.name == b.name && a.of == b.of && (a.space == b.space || !is_somewhere(b))
        });
        self.gone.sort_unstable();
        self.gone.dedup();
        let variables = &self.variables;
        self.gone
            .retain(|name| !variables.iter().any(|v| v.name == *name));
    }

    /// The names of the places of the program, and of what no debug
    /// information tells: a library that came without it.
    #[cfg(not(target_arch = "wasm32"))]
    fn take_symbols(&mut self, elf: &Elf<'_>) {
        for symbol in elf.symbols() {
            let Ok(low) = u16::try_from(symbol.address & 0xffff) else {
                continue;
            };
            let space = match symbol.address >> 16 {
                0 if symbol.is_function || symbol.is_global => {
                    if !symbol.is_variable {
                        self.labels.push((low, symbol.name.to_owned()));
                        continue;
                    }
                    Space::Flash(low)
                }
                0x80 if low >= 0x100 => Space::Ram(low),
                0x81 => Space::Eeprom(low),
                _ => continue,
            };
            let known = self.variables.iter().any(|v| v.space == space);
            if symbol.is_variable && !known {
                self.variables.push(Variable {
                    name: symbol.name.to_owned(),
                    of: None,
                    space,
                    kind: Kind::Bytes(u16::try_from(symbol.size).unwrap_or(u16::MAX).max(1)),
                    mine: false,
                });
            }
        }
        // Of two names of one place, the one a person would give.
        self.labels
            .sort_by_key(|(at, name)| (*at, name.starts_with('_'), name.clone()));
        self.labels.dedup_by_key(|(at, _)| *at);
    }

    /// The stretch of the person's file an address is in: of what was put
    /// inside of what, the innermost.
    fn run_at(&self, at: u16) -> Option<&Run> {
        let deep = |scope: usize| {
            let up = |n: &usize| self.scopes.get(*n).and_then(|s| s.inside);
            // No program goes this deep, and a file that says so is wrong.
            std::iter::successors(Some(scope), up).take(100).count()
        };
        let runs = self.runs.iter();
        runs.filter(|run| (run.at..run.end).contains(&at))
            .max_by_key(|run| deep(run.scope))
    }

    /// Where an address is, for a person.
    pub(crate) fn place(&self, at: u16) -> Place {
        if let Some(run) = self.run_at(at) {
            return Place {
                function: Some(self.scopes[run.scope].name.clone()),
                line: Some(run.line),
                scope: Some(run.scope),
            };
        }
        Place {
            function: self.function(at).map(str::to_owned),
            line: None,
            scope: None,
        }
    }

    /// The function an instruction is in, whoever wrote it: the one it is
    /// called by, not what was put inside.
    pub(crate) fn function(&self, at: u16) -> Option<&str> {
        let mut scopes = self.scopes.iter().filter(|scope| scope.inside.is_none());
        let scope = scopes.find(|scope| scope.has(at));
        scope.map(|scope| scope.name.as_str()).or_else(|| {
            let before = self.labels.partition_point(|(from, _)| *from <= at);
            let label = before.checked_sub(1).and_then(|n| self.labels.get(n));
            label.map(|(_, name)| name.as_str())
        })
    }

    /// The first line from `line` on that the program does something for, and
    /// where to stop before it. A line with nothing in the program gives the
    /// next one of the same file.
    pub(crate) fn stops_of(&self, line: u32) -> Option<(u32, Vec<u16>)> {
        let runs = || self.runs.iter().filter(|run| run.stop.is_some());
        let line = runs().map(|run| run.line).filter(|n| *n >= line).min()?;
        let mut stops: Vec<u16> = runs()
            .filter(|run| run.line == line)
            .filter_map(|run| run.stop)
            .collect();
        stops.sort_unstable();
        stops.dedup();
        Some((line, stops))
    }

    /// Where a function begins, in each place it is.
    pub(crate) fn stops_of_function(&self, name: &str) -> Vec<u16> {
        let named = |scope: &&Scope| scope.name == name;
        let first = |scope: &Scope| {
            let from = scope.ranges.iter().map(|(from, _)| *from);
            // Put inside another, a part of it may have been done ahead.
            let n = self.scopes.iter().position(|s| std::ptr::eq(s, scope));
            let runs = self.runs.iter().filter(|run| Some(run.scope) == n);
            let of_it = runs.filter_map(|run| run.stop).min();
            if scope.inside.is_some() {
                of_it.or(from.min())
            } else {
                from.min()
            }
        };
        let mut stops: Vec<u16> = self.scopes.iter().filter(named).filter_map(first).collect();
        if stops.is_empty() {
            let labels = self.labels.iter().filter(|(_, label)| label == name);
            stops.extend(labels.map(|(at, _)| *at));
        }
        stops.sort_unstable();
        stops.dedup();
        stops
    }

    /// Whether a function was put inside another, however deep, or is it.
    fn is_within(&self, scope: usize, outer: usize) -> bool {
        let up = |n: &usize| self.scopes.get(*n).and_then(|s| s.inside);
        std::iter::successors(Some(scope), up)
            .take(100)
            .any(|n| n == outer)
    }

    /// Where every line of the person's file begins but this one of this
    /// function: where a step may end. `into` counts those of functions that
    /// were put inside this one. An interrupt that comes on the way is not a
    /// step, unless it is where the program already is.
    pub(crate) fn stops_but(
        &self,
        scope: Option<usize>,
        line: Option<u32>,
        into: bool,
    ) -> Vec<u16> {
        let is_handler = |n: usize| self.scopes[n].name.starts_with("__vector_");
        self.stops_where(|run| {
            let Some(scope) = scope else {
                return !is_handler(run.scope);
            };
            if run.scope == scope {
                return line != Some(run.line);
            }
            !is_handler(run.scope) && (into || !self.is_within(run.scope, scope))
        })
    }

    /// Where the lines begin that are not of this function, nor of what was
    /// put inside it.
    pub(crate) fn stops_outside(&self, scope: usize) -> Vec<u16> {
        self.stops_where(|run| !self.is_within(run.scope, scope))
    }

    fn stops_where(&self, keep: impl Fn(&Run) -> bool) -> Vec<u16> {
        let runs = self.runs.iter().filter(|run| keep(run));
        let mut stops: Vec<u16> = runs.filter_map(|run| run.stop).collect();
        stops.sort_unstable();
        stops.dedup();
        stops
    }

    /// Where the way back is while the program is at `at`.
    pub(crate) fn frame(&self, at: u16) -> Option<&Frame> {
        self.frames
            .iter()
            .find(|frame| (frame.at..frame.end).contains(&at))
    }

    /// The names of the functions of the person's file, in the order of the
    /// lines they are at.
    pub(crate) fn functions(&self) -> Vec<&str> {
        let mut named: Vec<(u32, &str)> = Vec::new();
        for run in &self.runs {
            let name = self.scopes[run.scope].name.as_str();
            match named.iter_mut().find(|(_, known)| *known == name) {
                Some((line, _)) => *line = run.line.min(*line),
                None => named.push((run.line, name)),
            }
        }
        named.sort_unstable();
        named.retain(|(_, name)| *name != "?");
        named.into_iter().map(|(_, name)| name).collect()
    }
}

impl Scope {
    fn has(&self, at: u16) -> bool {
        self.ranges
            .iter()
            .any(|(from, to)| (*from..*to).contains(&at))
    }
}

/// Of a line that is in many places of a function, takes away as places to
/// stop those that were only done ahead of their time: after them the program
/// goes back to lines before this one, on its way to the rest of it.
#[cfg(not(target_arch = "wasm32"))]
fn ahead_of_their_time(runs: &mut [Run]) {
    for n in 0..runs.len() {
        let line = runs[n].line;
        let after = &runs[n + 1..];
        let again = after
            .iter()
            .position(|run| run.line == line && run.stop.is_some());
        let is_ahead = again.is_some_and(|m| after[..m].iter().any(|run| run.line < line));
        if is_ahead {
            runs[n].stop = None;
        }
    }
}

/// The line an address came from, when it is one of the person's file, and
/// whether a line begins there.
#[cfg(not(target_arch = "wasm32"))]
fn row_at(dwarf: &Dwarf<'_>, at: u16) -> Option<(Option<u32>, bool)> {
    let after = dwarf.rows.partition_point(|row| row.at <= u32::from(at));
    let row = dwarf.rows.get(after.checked_sub(1)?)?;
    if row.ends {
        return None;
    }
    // Of the rows of one address the last is what it does; and a line begins
    // there if any of them says so of it.
    let begins = dwarf.rows[..after]
        .iter()
        .rev()
        .take_while(|other| other.at == row.at)
        .any(|other| other.line == row.line && other.begins && !other.ends);
    Some((row.line, begins && row.at == u32::from(at)))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn index(dwarf: &Dwarf<'_>) -> HashMap<usize, usize> {
    let entries = dwarf.entries.iter().enumerate();
    entries.map(|(n, entry)| (entry.offset, n)).collect()
}

/// What an entry says, with what it leaves for others to say.
#[cfg(not(target_arch = "wasm32"))]
struct Said<'a> {
    name: Option<&'a str>,
    kind: Option<usize>,
    mine: bool,
}

#[cfg(not(target_arch = "wasm32"))]
fn said_in_full<'a>(
    entry: &Entry<'a>,
    dwarf: &Dwarf<'a>,
    index: &HashMap<usize, usize>,
) -> Said<'a> {
    let mut said = Said {
        name: entry.name,
        kind: entry.kind,
        mine: dwarf.is_mine(entry),
    };
    let mut from = entry;
    // Two or three at most, and never around in a circle.
    for _ in 0..4 {
        let Some(origin) = from.origin.and_then(|at| index.get(&at)) else {
            break;
        };
        from = &dwarf.entries[*origin];
        said.name = said.name.or(from.name);
        said.kind = said.kind.or(from.kind);
        said.mine |= dwarf.is_mine(from);
    }
    said
}

/// The address a variable is always at, if that is what is said of it.
#[cfg(not(target_arch = "wasm32"))]
fn place(location: &[u8]) -> Option<Space> {
    let [0x03, a, b, c, d] = *location else {
        return None;
    };
    let at = u16::from_le_bytes([a, b]);
    match (c, d) {
        (0, 0) => Some(Space::Flash(at)),
        (0x80, 0) => Some(Space::Ram(at)),
        (0x81, 0) => Some(Space::Eeprom(at)),
        _ => None,
    }
}

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use protobench_contracts::{
    Ampere, Change, Circuit, Drive, Element, ElementId, EngineError, Netlist, NodeId, PortId, Span,
    Time, Volt,
};

use crate::library::Spice;

/// A voltage is worth telling once it moved this much.
const RESOLUTION: f64 = 0.02;
/// A circuit whose voltages move less than this over a whole look ahead is at
/// rest.
const STILL: f64 = 1e-6;
/// From every node to ground, so ngspice always has an answer. What only this
/// holds counts as floating.
const LEAK: f64 = 1e12;
/// How far ahead it looks at first, in seconds, and at most.
const FIRST_LOOK: f64 = 1e-3;
const LONGEST_LOOK: f64 = 1.0;
/// Long enough to solve the instant after a change, short enough for no
/// capacitor to notice, in seconds.
const INSTANT: f64 = 1e-12;
/// How ngspice solves. The temperature is the 300 K of the built-in solver. And
/// its steps are a tenth of what it would take, for between two of them what is
/// read is on a straight line, and a current that dies away is not.
const OPTIONS: &str =
    ".options reltol=1e-5 abstol=1e-13 vntol=1e-7 gmin=1e-13 trtol=0.07 temp=26.85 tnom=26.85";

/// Circuits solved by ngspice.
///
/// What it remembers between runs is the voltage of each capacitor. After a
/// change it runs ahead from there and keeps what it saw, so moving through
/// time is reading, and only another change makes it solve again.
#[derive(Debug)]
pub struct Ngspice {
    spice: Spice,
    netlist: Netlist,
    drives: Vec<Drive>,
    floating: Vec<bool>,
    now: Time,
    ahead: Ahead,
    look: f64,
    next: Option<Time>,
}

/// What ngspice saw ahead: `values[row]` at `times[row]`, first every node, then
/// the current of every element.
#[derive(Debug, Default)]
struct Ahead {
    from: Time,
    /// In seconds since `from`.
    times: Vec<f64>,
    values: Vec<Vec<f64>>,
    /// The values now.
    here: Vec<f64>,
}

impl Ahead {
    fn at(&self, seconds: f64) -> Vec<f64> {
        let after = self.times.partition_point(|t| *t < seconds);
        let (Some(last), Some(high)) = (self.values.last(), self.values.get(after)) else {
            return self.values.last().cloned().unwrap_or_default();
        };
        let Some(before) = after.checked_sub(1) else {
            return high.clone();
        };
        debug_assert_eq!(last.len(), high.len());
        let (from, to) = (self.times[before], self.times[after]);
        let share = if to > from {
            (seconds - from) / (to - from)
        } else {
            1.0
        };
        let low = &self.values[before];
        low.iter()
            .zip(high)
            .map(|(a, b)| a + (b - a) * share)
            .collect()
    }
}

#[allow(clippy::needless_pass_by_value)] // It is what `map_err` hands over.
fn failed(error: String) -> EngineError {
    EngineError::Failed(format!("ngspice: {error}"))
}

impl Ngspice {
    /// Loads the ngspice library at `path`.
    pub fn open(path: &Path) -> Result<Self, EngineError> {
        Ok(Self {
            spice: Spice::open(path).map_err(failed)?,
            netlist: Netlist::default(),
            drives: Vec::new(),
            floating: Vec::new(),
            now: Time::ZERO,
            ahead: Ahead::default(),
            look: FIRST_LOOK,
            next: None,
        })
    }

    /// Where the library usually is, if it is installed.
    pub fn find() -> Option<PathBuf> {
        let named = std::env::var_os("PROTOBENCH_NGSPICE").map(PathBuf::from);
        let usual = [
            "/usr/lib/x86_64-linux-gnu/libngspice.so.0",
            "/usr/lib/aarch64-linux-gnu/libngspice.so.0",
            "/usr/lib64/libngspice.so.0",
            "/opt/homebrew/lib/libngspice.dylib",
            "/usr/local/lib/libngspice.dylib",
        ];
        named
            .into_iter()
            .chain(usual.map(PathBuf::from))
            .find(|path| path.exists())
    }

    /// The circuit as ngspice reads it, its capacitors charged as they are.
    fn lines(&self) -> Vec<String> {
        let mut lines = vec!["protobench".to_owned()];
        let mut saved = ".save all".to_owned();
        for (index, element) in self.netlist.elements.iter().enumerate() {
            let (a, b) = element.nodes();
            let (a, b) = (a.0, b.0);
            // Writing to a string does not fail.
            match element {
                Element::Resistor { resistance, .. } => {
                    lines.push(format!("Re{index} n{a} n{b} {:e}", resistance.0));
                    let _ = write!(saved, " @re{index}[i]");
                }
                Element::Capacitor { capacitance, .. } => {
                    let here = |node: u32| self.ahead.here.get(node as usize).copied();
                    let charged = here(a).unwrap_or(0.0) - here(b).unwrap_or(0.0);
                    let farads = capacitance.0;
                    lines.push(format!("Ce{index} n{a} n{b} {farads:e} ic={charged:.12e}"));
                    let _ = write!(saved, " @ce{index}[i]");
                }
                Element::Coil {
                    inductance, series, ..
                } => {
                    // The currents come after the voltages, in their order.
                    let held = self.ahead.here.get(self.netlist.nodes as usize + index);
                    let held = held.copied().unwrap_or(0.0);
                    let (henries, ohms) = (inductance.0, series.0);
                    lines.push(format!(
                        "Le{index} n{a} wire{index} {henries:e} ic={held:.12e}"
                    ));
                    lines.push(format!("Rwire{index} wire{index} n{b} {ohms:e}"));
                    let _ = write!(saved, " @le{index}[i]");
                }
                Element::Diode { model, .. } => {
                    let (is, n, rs) = (model.saturation.0, model.emission, model.series.0);
                    lines.push(format!("De{index} n{a} n{b} model{index}"));
                    lines.push(format!(".model model{index} D(IS={is:e} N={n} RS={rs:e})"));
                    let _ = write!(saved, " @de{index}[id]");
                }
                Element::Transistor { base, model, .. } => {
                    let (is, f, r) = (model.saturation.0, model.gain, model.reverse_gain);
                    lines.push(format!("Qe{index} n{a} n{} n{b} model{index}", base.0));
                    lines.push(format!(".model model{index} NPN(IS={is:e} BF={f} BR={r})"));
                    let _ = write!(saved, " @qe{index}[ic] @qe{index}[ib]");
                }
                Element::Field { gate, model, .. } => {
                    let (volts, steep) = (model.threshold.0, model.steepness);
                    lines.push(format!("Me{index} n{a} n{} n{b} n{b} model{index}", gate.0));
                    // Its channel alone: the two diodes from its body next to
                    // nothing.
                    let none = "IS=1e-30 LEVEL=1";
                    lines.push(format!(
                        ".model model{index} NMOS({none} VTO={volts:e} KP={steep:e})"
                    ));
                    let _ = write!(saved, " @me{index}[id] @me{index}[ig]");
                }
                // `load` refuses the rest.
                _ => {}
            }
        }
        for (index, (node, drive)) in self.netlist.ports.iter().zip(&self.drives).enumerate() {
            if let Drive::Source {
                voltage,
                resistance,
            } = drive
            {
                lines.push(format!("Vp{index} p{index} 0 {:e}", voltage.0));
                lines.push(format!("Rp{index} p{index} n{} {:e}", node.0, resistance.0));
            }
        }
        for node in 0..self.netlist.nodes {
            lines.push(format!("Rl{node} n{node} 0 {LEAK:e}"));
        }
        lines.push(saved);
        lines.push(OPTIONS.to_owned());
        lines.push(".end".to_owned());
        lines
    }

    /// Runs from now for `seconds`.
    fn run(&self, seconds: f64) -> Result<Ahead, String> {
        // Nothing to remove the first time, and that is no failure.
        let _ = self.spice.run("remcirc");
        let _ = self.spice.run("destroy all");
        self.spice.circuit(&self.lines())?;
        let (step, longest) = (seconds / 1e4, seconds / 50.0);
        self.spice
            .run(&format!("tran {step:e} {seconds:e} 0 {longest:e} uic"))?;
        let times = self.spice.vector("time")?;
        let mut columns = Vec::new();
        for node in 0..self.netlist.nodes {
            columns.push(self.spice.vector(&format!("n{node}"))?);
        }
        for (index, element) in self.netlist.elements.iter().enumerate() {
            columns.push(self.spice.vector(&match element {
                Element::Capacitor { .. } => format!("@ce{index}[i]"),
                Element::Coil { .. } => format!("@le{index}[i]"),
                Element::Diode { .. } => format!("@de{index}[id]"),
                Element::Transistor { .. } => format!("@qe{index}[ic]"),
                Element::Field { .. } => format!("@me{index}[id]"),
                _ => format!("@re{index}[i]"),
            })?);
        }
        // The bases after everything, in the order of their elements.
        for (index, element) in self.netlist.elements.iter().enumerate() {
            let vector = match element {
                Element::Field { .. } => format!("@me{index}[ig]"),
                element if element.base().is_some() => format!("@qe{index}[ib]"),
                _ => continue,
            };
            columns.push(self.spice.vector(&vector)?);
        }
        if columns.iter().any(|c| c.len() != times.len()) {
            return Err("vectors of different lengths".into());
        }
        // The first row is what it was told to start from, not yet solved.
        let first = 1.min(times.len().saturating_sub(1));
        let values: Vec<Vec<f64>> = (first..times.len())
            .map(|row| columns.iter().map(|c| c[row]).collect())
            .collect();
        Ok(Ahead {
            from: self.now,
            times: times[first..].to_vec(),
            here: values.first().cloned().unwrap_or_default(),
            values,
        })
    }

    /// What a node has to itself: whether something other than the leak holds
    /// it, through whatever is between.
    fn find_floating(&mut self) {
        let mut held = vec![false; self.netlist.nodes as usize];
        for (node, drive) in self.netlist.ports.iter().zip(&self.drives) {
            held[node.0 as usize] |= *drive != Drive::HighZ;
        }
        loop {
            let mut spread = false;
            for element in &self.netlist.elements {
                let (a, b) = element.nodes();
                for other in [Some(b), element.base()].into_iter().flatten() {
                    let (a, b) = (a.0 as usize, other.0 as usize);
                    spread |= held[a] != held[b];
                    let either = held[a] || held[b];
                    (held[a], held[b]) = (either, either);
                }
            }
            if !spread {
                break;
            }
        }
        self.floating = held.into_iter().map(|h| !h).collect();
    }

    /// Looks ahead from now and finds the next instant worth telling.
    fn look_ahead(&mut self) -> Result<(), String> {
        self.next = None;
        let has_memory =
            |e: &Element| matches!(e, Element::Capacitor { .. } | Element::Coil { .. });
        if !self.netlist.elements.iter().any(has_memory) {
            self.ahead = self.run(INSTANT)?;
            return Ok(());
        }
        let here = std::mem::take(&mut self.ahead.here);
        self.ahead.here.clone_from(&here);
        self.ahead = self.run(self.look)?;
        self.find_next();
        Ok(())
    }

    fn find_next(&mut self) {
        let nodes = self.netlist.nodes as usize;
        let here = &self.ahead.here;
        let past = (self.now - self.ahead.from).as_secs_f64();
        let moved = |row: &[f64]| {
            let pairs = row[..nodes].iter().zip(here).zip(&self.floating);
            pairs
                .filter(|(_, floating)| !**floating)
                .fold(0.0_f64, |most, ((a, b), _)| most.max((a - b).abs()))
        };
        let rows = self.ahead.times.iter().zip(&self.ahead.values);
        let mut most = 0.0_f64;
        let mut before = (past, 0.0);
        for (&time, row) in rows.filter(|(time, _)| **time > past) {
            let distance = moved(row);
            if distance >= RESOLUTION {
                // Where, between two rows, it got that far.
                let share = (RESOLUTION - before.1) / (distance - before.1).max(1e-30);
                let at = before.0 + (time - before.0) * share.clamp(0.0, 1.0);
                self.next = Some((self.ahead.from + span(at)).max(self.now + Span::from_ps(1)));
                return;
            }
            most = most.max(distance);
            before = (time, distance);
        }
        if most > STILL || past > 0.0 && before.0 > past {
            // Still on its way: look again from the end, further.
            let end = self.ahead.times.last().copied().unwrap_or(0.0);
            self.look = (self.look * 4.0).min(LONGEST_LOOK);
            self.next = (most > STILL)
                .then(|| (self.ahead.from + span(end)).max(self.now + Span::from_ps(1)));
        }
    }
}

/// Seconds as a span, rounded to the picosecond.
fn span(seconds: f64) -> Span {
    // At most a look ahead, and never negative.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Span::from_ps((seconds * 1e12).round() as u64)
}

impl Circuit for Ngspice {
    fn load(&mut self, at: Time, netlist: &Netlist) -> Result<(), EngineError> {
        for element in &netlist.elements {
            match element {
                Element::Resistor { .. }
                | Element::Capacitor { .. }
                | Element::Coil { .. }
                | Element::Diode { .. }
                | Element::Transistor { .. }
                | Element::Field { .. } => {}
                other => return Err(EngineError::Unsupported(format!("{other:?}"))),
            }
        }
        self.now = at;
        self.drives = vec![Drive::HighZ; netlist.ports.len()];
        self.netlist = netlist.clone();
        self.ahead = Ahead::default();
        self.next = None;
        Ok(())
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.next
    }

    fn advance(&mut self, to: Time) -> Result<(), EngineError> {
        let arrived = self.next == Some(to);
        self.now = to;
        if self.next.is_none() {
            return Ok(());
        }
        let past = (to - self.ahead.from).as_secs_f64();
        let here = self.ahead.at(past);
        if !arrived {
            // On the way: the next event stays, measured from where it was.
            self.ahead.here = here;
            return Ok(());
        }
        self.ahead.here = here;
        let end = self.ahead.times.last().copied().unwrap_or(0.0);
        if past + 1e-12 >= end {
            self.look_ahead().map_err(failed)?;
        } else {
            self.next = None;
            self.find_next();
            if self.next.is_none() {
                self.look_ahead().map_err(failed)?;
            }
        }
        Ok(())
    }

    fn change(&mut self, change: Change) -> Result<(), EngineError> {
        match change {
            Change::Drive { port, drive } => self.drives[port.0 as usize] = drive,
            Change::Resistance {
                element,
                resistance: new,
            } => {
                let element = &mut self.netlist.elements[element.0 as usize];
                let Element::Resistor { resistance, .. } = element else {
                    return Err(EngineError::Unsupported("only a resistor changes".into()));
                };
                *resistance = new;
            }
            other => return Err(EngineError::Unsupported(format!("{other:?}"))),
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<(), EngineError> {
        self.find_floating();
        self.look = FIRST_LOOK;
        self.look_ahead().map_err(failed)
    }

    fn voltage(&self, node: NodeId) -> Option<Volt> {
        let node = node.0 as usize;
        let floating = self.floating.get(node).copied().unwrap_or(true);
        let voltage = self.ahead.here.get(node).copied();
        voltage.filter(|_| !floating).map(Volt)
    }

    fn base_current(&self, element: ElementId) -> Ampere {
        let elements = &self.netlist.elements;
        let index = element.0 as usize;
        if elements[index].base().is_none() {
            return Ampere(0.0);
        }
        let bases = elements[..index].iter().filter(|e| e.base().is_some());
        let at = self.netlist.nodes as usize + elements.len() + bases.count();
        Ampere(self.ahead.here.get(at).copied().unwrap_or(0.0))
    }

    fn current(&self, element: ElementId) -> Ampere {
        let at = self.netlist.nodes as usize + element.0 as usize;
        Ampere(self.ahead.here.get(at).copied().unwrap_or(0.0))
    }

    fn port_current(&self, port: PortId) -> Ampere {
        let node = self.netlist.ports[port.0 as usize];
        match (self.drives[port.0 as usize], self.voltage(node)) {
            (
                Drive::Source {
                    voltage,
                    resistance,
                },
                Some(node),
            ) => (voltage - node) / resistance,
            _ => Ampere(0.0),
        }
    }
}

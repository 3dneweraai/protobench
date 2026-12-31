use protobench_contracts::state;

use super::Block;

/// How many things ask, and how many lines they are led to.
const SOURCES: usize = 62;
const LINES: usize = 32;

/// The interrupt matrix: which line of the processor each source is led to,
/// and which of the lines that ask is let in (chapter 8 of the manual).
#[derive(Debug, Clone)]
pub(crate) struct Interrupts {
    leads: [u32; SOURCES],
    gate: u32,
    enabled: u32,
    /// Lines that remember a rise until they are cleared.
    is_edge: u32,
    clear: u32,
    level: u32,
    risen: u32,
    priority: [u32; LINES],
    threshold: u32,
    /// The sources that ask.
    sources: u64,
}

state!(struct Interrupts {
    leads, gate, enabled, is_edge, clear, level, risen, priority, threshold, sources,
} leaves {});

impl Interrupts {
    pub(crate) const fn new() -> Self {
        Self {
            leads: [0; SOURCES],
            gate: 1,
            enabled: 0,
            is_edge: 0,
            clear: 0,
            level: 0,
            risen: 0,
            priority: [0; LINES],
            threshold: 0,
            sources: 0,
        }
    }

    /// Takes which sources ask now.
    pub(crate) fn hear(&mut self, sources: u64) {
        if self.sources != sources {
            self.sources = sources;
            self.lead();
        }
    }

    fn lead(&mut self) {
        let mut level = 0;
        for (source, lead) in self.leads.iter().enumerate() {
            level |= ((self.sources >> source & 1) as u32) << (lead & 31);
        }
        // The line 0 leads nowhere: it is where a source that is not used is.
        level &= !1;
        // The driver of Espressif sets a bit to clear a line and never takes it
        // back, and its next edge is still to be heard: it is a pulse.
        self.risen |= level & !self.level & self.is_edge;
        self.level = level;
    }

    const fn pending(&self) -> u32 {
        self.level & !self.is_edge | self.risen & self.is_edge
    }

    /// The line that is let in: of those with the highest priority, the
    /// lowest.
    pub(crate) fn line(&self) -> Option<u8> {
        let mut asking = self.pending() & self.enabled;
        let mut best = (self.threshold.max(1) - 1, None);
        while asking != 0 {
            let line = asking.trailing_zeros();
            asking &= asking - 1;
            let priority = self.priority[line as usize];
            if priority > best.0 {
                best = (priority, u8::try_from(line).ok());
            }
        }
        best.1
    }
}

impl Block for Interrupts {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        Some(match at {
            0..0xf8 => self.leads[at as usize / 4],
            0xf8 => self.sources as u32,
            0xfc => (self.sources >> 32) as u32,
            0x100 => self.gate,
            0x104 => self.enabled,
            0x108 => self.is_edge,
            0x10c => self.clear,
            0x110 => self.pending(),
            0x114..0x194 => self.priority[(at as usize - 0x114) / 4],
            0x194 => self.threshold,
            0x7fc => 0x0200_7210,
            _ => return None,
        })
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        match at {
            0..0xf8 => {
                self.leads[at as usize / 4] = value & 31;
                self.lead();
            }
            0x100 => self.gate = value & 1,
            0x104 => self.enabled = value,
            0x108 => self.is_edge = value,
            0x10c => {
                self.clear = value;
                self.risen &= !value;
            }
            0x114..0x194 => self.priority[(at as usize - 0x114) / 4] = value & 15,
            0x194 => self.threshold = value & 15,
            _ => return None,
        }
        Some(())
    }
}

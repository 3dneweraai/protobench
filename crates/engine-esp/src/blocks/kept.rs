use protobench_contracts::state;

use super::Block;

/// Registers that keep what is written and do nothing with it here. Which
/// ones, whoever makes it says: another one stops the run.
#[derive(Debug)]
pub(crate) struct Kept {
    words: Vec<u32>,
    first: &'static [(u32, u32)],
    spans: &'static [(u32, u32)],
}

state!(struct Kept { words } leaves { first, spans });

impl Kept {
    /// `spans` are the offsets it has, the first and the last of each, and
    /// `first` what some of them hold after a reset.
    pub(crate) fn new(spans: &'static [(u32, u32)], first: &'static [(u32, u32)]) -> Self {
        let last = spans.iter().map(|span| span.1).max().unwrap_or(0);
        let mut kept = Self {
            words: vec![0; last as usize / 4 + 1],
            first,
            spans,
        };
        kept.reset();
        kept
    }

    pub(crate) fn reset(&mut self) {
        self.words.fill(0);
        for (at, value) in self.first {
            self.words[*at as usize / 4] = *value;
        }
    }

    pub(crate) fn has(&self, at: u32) -> bool {
        self.spans
            .iter()
            .any(|span| (span.0..=span.1).contains(&at))
    }

    /// The word at an offset it has.
    pub(crate) fn get(&self, at: u32) -> u32 {
        self.words.get(at as usize / 4).copied().unwrap_or(0)
    }

    pub(crate) fn set(&mut self, at: u32, value: u32) {
        if let Some(word) = self.words.get_mut(at as usize / 4) {
            *word = value;
        }
    }
}

impl Block for Kept {
    fn read(&mut self, at: u32, _: u64) -> Option<u32> {
        self.has(at).then(|| self.get(at))
    }

    fn write(&mut self, at: u32, value: u32, _: u64) -> Option<()> {
        self.has(at).then(|| self.set(at, value))
    }
}

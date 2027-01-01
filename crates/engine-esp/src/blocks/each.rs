use std::ops::{Deref, DerefMut};

use protobench_contracts::{State, Unfit};

/// Some of the same block.
#[derive(Debug)]
pub(crate) struct Each<T, const N: usize>(pub(crate) [T; N]);

impl<T, const N: usize> Deref for Each<T, N> {
    type Target = [T; N];

    fn deref(&self) -> &[T; N] {
        &self.0
    }
}

impl<T, const N: usize> DerefMut for Each<T, N> {
    fn deref_mut(&mut self) -> &mut [T; N] {
        &mut self.0
    }
}

impl<T: State, const N: usize> State for Each<T, N> {
    fn save(&self, to: &mut Vec<u8>) {
        self.0.as_slice().save(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.0.as_mut_slice().restore(from)
    }
}

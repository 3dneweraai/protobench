use core::ops::{Add, Div, Mul, Neg, Sub};

use crate::Span;

macro_rules! unit {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
        pub struct $name(pub f64);

        impl Add for $name {
            type Output = Self;
            fn add(self, other: Self) -> Self { Self(self.0 + other.0) }
        }
        impl Sub for $name {
            type Output = Self;
            fn sub(self, other: Self) -> Self { Self(self.0 - other.0) }
        }
        impl Neg for $name {
            type Output = Self;
            fn neg(self) -> Self { Self(-self.0) }
        }
        impl Mul<f64> for $name {
            type Output = Self;
            fn mul(self, factor: f64) -> Self { Self(self.0 * factor) }
        }
    };
}

unit!(
    /// Electric potential.
    Volt
);
unit!(
    /// Electric current.
    Ampere
);
unit!(
    /// Resistance.
    Ohm
);
unit!(
    /// Power.
    Watt
);
unit!(
    /// Energy.
    Joule
);

unit!(
    /// Electric charge.
    Coulomb
);
unit!(
    /// Capacitance.
    Farad
);
unit!(
    /// Inductance.
    Henry
);

/// A clock frequency, in whole hertz. An integer, so cycle counts convert to
/// time without rounding drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hertz(pub core::num::NonZeroU64);

impl Hertz {
    /// `None` when `hz` is zero: a stopped clock has no frequency.
    pub const fn new(hz: u64) -> Option<Self> {
        match core::num::NonZeroU64::new(hz) {
            Some(hz) => Some(Self(hz)),
            None => None,
        }
    }

    /// The value in hertz.
    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

impl Mul<Ampere> for Volt {
    type Output = Watt;
    fn mul(self, current: Ampere) -> Watt {
        Watt(self.0 * current.0)
    }
}

impl Div<Ohm> for Volt {
    type Output = Ampere;
    fn div(self, resistance: Ohm) -> Ampere {
        Ampere(self.0 / resistance.0)
    }
}

impl Mul<Ohm> for Ampere {
    type Output = Volt;
    fn mul(self, resistance: Ohm) -> Volt {
        Volt(self.0 * resistance.0)
    }
}

impl Mul<Span> for Watt {
    type Output = Joule;
    fn mul(self, span: Span) -> Joule {
        Joule(self.0 * span.as_secs_f64())
    }
}

impl Mul<Span> for Ampere {
    type Output = Coulomb;
    fn mul(self, span: Span) -> Coulomb {
        Coulomb(self.0 * span.as_secs_f64())
    }
}

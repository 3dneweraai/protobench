//! What something is at an instant, as bytes: to compare it, to keep it, and to
//! put it back.
//!
//! The bytes are only for the very thing they came from, built the same way.
//! They say nothing of what they are, and are no format for a file.
//!
//! Every struct names all its fields in [`state!`](macro@crate::state), those that
//! are kept and those that are left out. A field added later that is in neither
//! list does not compile: a state that forgets something is a run that goes
//! back to somewhere else.

use alloc::{boxed::Box, collections::VecDeque, string::String, vec::Vec};
use core::fmt;

use crate::{
    Ampere, Coulomb, Drive, EngineError, Farad, Henry, Joule, Ohm, Span, Time, Volt, Watt,
};

/// Bytes that are not the state of what was to be put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unfit;

impl fmt::Display for Unfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("what was kept is the state of something else")
    }
}

impl core::error::Error for Unfit {}

impl From<Unfit> for EngineError {
    fn from(unfit: Unfit) -> Self {
        Self::Failed(alloc::format!("{unfit}"))
    }
}

/// Something with a state that is kept and put back where it is, so that
/// whoever holds a part of it goes on holding it.
#[diagnostic::on_unimplemented(
    message = "nobody said what the state of `{Self}` is",
    label = "this is to be kept, and does not say how",
    note = "next to `{Self}`, name all its fields: `state!(struct {Self} {{ kept }} leaves {{ not_kept }});`, \
            or `state!(value {Self} {{ .. }});` for one that is nothing but its state",
    note = "or, where it is a field that never changes or is only there to be fast, put it in the `leaves` \
            of the `state!` it is in"
)]
pub trait State {
    /// Appends all of its state.
    fn save(&self, to: &mut Vec<u8>);

    /// Takes its state off the front of `from`. When that is not its own, it
    /// is left half way, fit for nothing but another state or a reset.
    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit>;
}

/// Something that is nothing but its state, and is made anew from it.
#[diagnostic::on_unimplemented(
    message = "nobody said what the state of `{Self}` is",
    label = "this is to be kept, and does not say how",
    note = "next to `{Self}`, name all its fields: `state!(value {Self} {{ .. }});`, or its variants: \
            `state!(enum {Self} {{ .. }});`",
    note = "one that has what is not of its state, and is put back where it is, says so: \
            `state!(struct {Self} {{ kept }} leaves {{ not_kept }});`",
    note = "or, where it is a field that never changes or is only there to be fast, put it in the `leaves` \
            of the `state!` it is in"
)]
pub trait Value: Sized {
    /// Appends it.
    fn to_state(&self, to: &mut Vec<u8>);

    /// Takes one off the front of `from`.
    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit>;
}

impl<T: Value> State for T {
    fn save(&self, to: &mut Vec<u8>) {
        self.to_state(to);
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        *self = T::from_state(from)?;
        Ok(())
    }
}

/// One after the other, and never more or fewer of them: how many there are is
/// part of how the thing was built.
impl<T: State> State for [T] {
    fn save(&self, to: &mut Vec<u8>) {
        for one in self {
            one.save(to);
        }
    }

    fn restore(&mut self, from: &mut &[u8]) -> Result<(), Unfit> {
        self.iter_mut().try_for_each(|one| one.restore(from))
    }
}

/// Says what the state of a type is, by the names of all it has.
///
/// `struct` is put back where it is, field by field, and what it `leaves` out
/// stays as it was: what never changes, and what is only there to be fast.
/// `value` is made anew. `enum` is for one with nothing in its variants.
///
/// ```
/// use protobench_contracts::{State, state};
///
/// #[derive(Clone, Copy, Debug, PartialEq)]
/// enum Way { Up, Down }
/// state!(enum Way { Up, Down });
///
/// #[derive(Debug, PartialEq)]
/// struct Lift { name: String, floor: u8, way: Way }
/// state!(struct Lift { floor, way } leaves { name });
///
/// let mut lift = Lift { name: "A".into(), floor: 3, way: Way::Down };
/// let mut kept = Vec::new();
/// lift.save(&mut kept);
/// (lift.floor, lift.way) = (7, Way::Up);
/// lift.restore(&mut &kept[..]).unwrap();
/// assert_eq!((lift.floor, lift.way), (3, Way::Down));
/// ```
#[macro_export]
macro_rules! state {
    (struct $name:ty { $($kept:ident),* $(,)? } $(leaves { $($(#[$when:meta])* $left:ident),* $(,)? })?) => {
        impl $crate::State for $name {
            fn save(&self, to: &mut Vec<u8>) {
                // Never called: it does not compile while a field is missing.
                let _ = |all: Self| $crate::list_the_new_field_in_state_to_keep_it_or_in_its_leaves_not_to! {
                    $($kept: all.$kept,)*
                    $($($(#[$when])* $left: all.$left,)*)?
                };
                $($crate::State::save(&self.$kept, to);)*
            }

            fn restore(&mut self, from: &mut &[u8]) -> Result<(), $crate::Unfit> {
                $($crate::State::restore(&mut self.$kept, from)?;)*
                Ok(())
            }
        }
    };
    (value $name:ty { $($kept:ident),* $(,)? }) => {
        impl $crate::Value for $name {
            fn to_state(&self, to: &mut Vec<u8>) {
                $($crate::Value::to_state(&self.$kept, to);)*
            }

            fn from_state(from: &mut &[u8]) -> Result<Self, $crate::Unfit> {
                Ok($crate::list_the_new_field_in_state_to_keep_it_or_in_its_leaves_not_to! {
                    $($kept: $crate::Value::from_state(from)?,)*
                })
            }
        }
    };
    (enum $name:ty { $($one:ident),* $(,)? }) => {
        impl $crate::Value for $name {
            fn to_state(&self, to: &mut Vec<u8>) {
                // One that is not in the list does not compile.
                match self {
                    $(Self::$one)|* => {}
                }
                let place = [$(Self::$one),*].iter().position(|one| one == self);
                to.push(place.and_then(|n| u8::try_from(n).ok()).unwrap_or(u8::MAX));
            }

            fn from_state(from: &mut &[u8]) -> Result<Self, $crate::Unfit> {
                let place = usize::from(<u8 as $crate::Value>::from_state(from)?);
                [$(Self::$one),*].get(place).copied().ok_or($crate::Unfit)
            }
        }
    };
}

/// A struct made of all its fields, for [`state!`](macro@crate::state): to be
/// used by nothing else. Its own name is what the compiler tells who added a
/// field and did not say in `state!` what becomes of it. It says which field
/// too, and where the `state!` is. In a pattern it would not: there it takes a
/// field that a macro did not name for one that cannot be seen.
#[doc(hidden)]
#[macro_export]
macro_rules! list_the_new_field_in_state_to_keep_it_or_in_its_leaves_not_to {
    ($($all:tt)*) => {
        Self { $($all)* }
    };
}

/// The two methods of an [`Engine`](crate::Engine), or of a
/// [`Circuit`](crate::Circuit), whose whole state is its [`State`].
#[macro_export]
macro_rules! snapshots {
    () => {
        fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), $crate::EngineError> {
            $crate::State::save(self, to);
            Ok(())
        }

        fn rewind(&mut self, from: &mut &[u8]) -> Result<(), $crate::EngineError> {
            Ok($crate::State::restore(self, from)?)
        }
    };
}

/// Takes `N` bytes off the front.
fn take<const N: usize>(from: &mut &[u8]) -> Result<[u8; N], Unfit> {
    let (first, rest) = from.split_first_chunk().ok_or(Unfit)?;
    *from = rest;
    Ok(*first)
}

macro_rules! numbers {
    ($($number:ty),*) => {
        $(impl Value for $number {
            fn to_state(&self, to: &mut Vec<u8>) {
                to.extend_from_slice(&self.to_le_bytes());
            }

            fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
                take(from).map(Self::from_le_bytes)
            }
        })*
    };
}

numbers!(u8, u16, u32, u64, i32, i64, f32, f64);

macro_rules! units {
    ($($unit:ident),*) => {
        $(impl Value for $unit {
            fn to_state(&self, to: &mut Vec<u8>) {
                self.0.to_state(to);
            }

            fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
                f64::from_state(from).map(Self)
            }
        })*
    };
}

units!(Volt, Ampere, Ohm, Watt, Joule, Coulomb, Farad, Henry);

impl Value for usize {
    fn to_state(&self, to: &mut Vec<u8>) {
        // The same bytes in a browser, where it is half as long: and so for
        // the largest there is, which stands for none.
        let long = u64::try_from(*self).ok().filter(|_| *self != Self::MAX);
        long.unwrap_or(u64::MAX).to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        match u64::from_state(from)? {
            u64::MAX => Ok(Self::MAX),
            long => Self::try_from(long).map_err(|_| Unfit),
        }
    }
}

impl Value for bool {
    fn to_state(&self, to: &mut Vec<u8>) {
        to.push(u8::from(*self));
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        match u8::from_state(from)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Unfit),
        }
    }
}

impl Value for Time {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.as_ps().to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        u64::from_state(from).map(Self::from_ps)
    }
}

impl Value for Span {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.as_ps().to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        u64::from_state(from).map(Self::from_ps)
    }
}

impl Value for Drive {
    fn to_state(&self, to: &mut Vec<u8>) {
        let source = match *self {
            Self::HighZ => None,
            Self::Source {
                voltage,
                resistance,
            } => Some((voltage, resistance)),
        };
        source.to_state(to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let source = Option::<(Volt, Ohm)>::from_state(from)?;
        Ok(
            source.map_or(Self::HighZ, |(voltage, resistance)| Self::Source {
                voltage,
                resistance,
            }),
        )
    }
}

impl<T: Value> Value for Option<T> {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.is_some().to_state(to);
        if let Some(value) = self {
            value.to_state(to);
        }
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        bool::from_state(from)?
            .then(|| T::from_state(from))
            .transpose()
    }
}

impl<T: Value, const N: usize> Value for [T; N] {
    fn to_state(&self, to: &mut Vec<u8>) {
        for one in self {
            one.to_state(to);
        }
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let all: Result<Vec<T>, Unfit> = (0..N).map(|_| T::from_state(from)).collect();
        all?.try_into().map_err(|_| Unfit)
    }
}

impl<T: Value> Value for Box<T> {
    fn to_state(&self, to: &mut Vec<u8>) {
        T::to_state(self, to);
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        T::from_state(from).map(Self::new)
    }
}

impl<T: Value> Value for Vec<T> {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.len().to_state(to);
        for one in self {
            one.to_state(to);
        }
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let count = usize::from_state(from)?;
        (0..count).map(|_| T::from_state(from)).collect()
    }
}

impl<T: Value> Value for VecDeque<T> {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.len().to_state(to);
        for one in self {
            one.to_state(to);
        }
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        Vec::from_state(from).map(Self::from)
    }
}

impl Value for String {
    fn to_state(&self, to: &mut Vec<u8>) {
        self.len().to_state(to);
        to.extend_from_slice(self.as_bytes());
    }

    fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
        let count = usize::from_state(from)?;
        let (text, rest) = from.split_at_checked(count).ok_or(Unfit)?;
        *from = rest;
        Self::from_utf8(text.to_vec()).map_err(|_| Unfit)
    }
}

macro_rules! tuples {
    ($(($($one:ident $n:tt),*))*) => {
        $(impl<$($one: Value),*> Value for ($($one,)*) {
            fn to_state(&self, to: &mut Vec<u8>) {
                $(self.$n.to_state(to);)*
            }

            fn from_state(from: &mut &[u8]) -> Result<Self, Unfit> {
                Ok(($($one::from_state(from)?,)*))
            }
        })*
    };
}

tuples! {
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
}

#[cfg(test)]
mod tests {
    use alloc::{string::ToString, vec};

    use super::*;

    fn goes_around<T: Value + PartialEq + fmt::Debug>(value: &T) {
        let mut bytes = Vec::new();
        value.to_state(&mut bytes);
        let mut from = &bytes[..];
        assert_eq!(T::from_state(&mut from).as_ref(), Ok(value));
        assert!(from.is_empty(), "{value:?} left {} bytes", from.len());
        // Cut anywhere, it is refused and never made up.
        for end in 0..bytes.len() {
            assert_eq!(T::from_state(&mut &bytes[..end]), Err(Unfit), "{value:?}");
        }
    }

    #[test]
    fn what_is_kept_comes_back() {
        goes_around(&(1_u8, 0xfffe_u16, u32::MAX, u64::MAX));
        goes_around(&(-5_i32, i64::MIN, -0.1_f32, 1e-300));
        goes_around(&(usize::MAX, true, false));
        goes_around(&(Time::from_ps(7), Span::from_ms(9)));
        goes_around(&(Volt(5.0), Ampere(-1e-9), Ohm(220.0), Watt(0.5)));
        goes_around(&(Joule(1.0), Coulomb(2.0), Farad(1e-7), Henry(1e-2)));
        goes_around(&[Drive::HighZ, drive()]);
        goes_around(&vec![Some(3_u16), None]);
        goes_around(&VecDeque::from([(Time::ZERO, true)]));
        goes_around(&(Box::new([1_u8; 40]), "à vista".to_string()));
    }

    fn drive() -> Drive {
        Drive::Source {
            voltage: Volt(5.0),
            resistance: Ohm(25.0),
        }
    }

    #[test]
    fn a_number_is_the_same_to_the_last_bit() {
        let mut bytes = Vec::new();
        for number in [-0.0, f64::MIN_POSITIVE / 8.0, f64::INFINITY, 0.1 + 0.2] {
            bytes.clear();
            number.to_state(&mut bytes);
            let back = f64::from_state(&mut &bytes[..]).unwrap();
            assert_eq!(back.to_bits(), number.to_bits());
        }
    }

    #[test]
    fn what_is_not_a_state_is_refused() {
        assert_eq!(bool::from_state(&mut &[2][..]), Err(Unfit));
        assert_eq!(Option::<u8>::from_state(&mut &[7, 0][..]), Err(Unfit));
        // A length nothing is behind takes no memory for it.
        let mut bytes = Vec::new();
        usize::MAX.to_state(&mut bytes);
        assert_eq!(Vec::<u64>::from_state(&mut &bytes[..]), Err(Unfit));
        assert_eq!(String::from_state(&mut &bytes[..]), Err(Unfit));
        let mut bytes = Vec::new();
        1_usize.to_state(&mut bytes);
        bytes.push(0xff);
        assert_eq!(String::from_state(&mut &bytes[..]), Err(Unfit));
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Way {
        Up,
        Down,
    }
    state!(
        enum Way {
            Up,
            Down,
        }
    );

    #[derive(Debug, PartialEq)]
    struct Stop {
        floor: u8,
        way: Way,
    }
    state!(value Stop { floor, way });

    #[derive(Debug, PartialEq)]
    struct Lift {
        next: Option<Stop>,
        people: u16,
        name: String,
    }
    state!(struct Lift { next, people } leaves { name });

    #[test]
    fn a_struct_keeps_what_it_says_and_leaves_the_rest() {
        let stop = |floor, way| Some(Stop { floor, way });
        let mut lift = Lift {
            next: stop(4, Way::Down),
            people: 300,
            name: "A".into(),
        };
        let mut kept = Vec::new();
        lift.save(&mut kept);
        lift = Lift {
            next: stop(1, Way::Up),
            people: 0,
            name: "B".into(),
        };
        let mut from = &kept[..];
        lift.restore(&mut from).unwrap();
        assert_eq!(from, []);
        assert_eq!((lift.next, lift.people), (stop(4, Way::Down), 300));
        assert_eq!(lift.name, "B");
        // The third way there is not.
        kept[2] = 2;
        assert_eq!(Option::<Stop>::from_state(&mut &kept[..]), Err(Unfit));
    }
}
